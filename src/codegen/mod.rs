use crate::error::{AxiomError, ErrorKind, Result};
use crate::parser::ast::BinOp;
use crate::types::{Type, TypedExpr, TypedExprKind, TypedFn, TypedModule};
use cranelift_codegen::ir::{types as cl_types, AbiParam, InstBuilder, Signature, UserFuncName};
use cranelift_codegen::isa::CallConv;
use cranelift_codegen::settings::{self, Configurable};
use cranelift_codegen::Context;
use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext, Variable};
use cranelift_module::{FuncId, Linkage, Module};
use cranelift_object::{ObjectBuilder, ObjectModule};
use std::collections::HashMap;
use std::path::Path;
use std::process::Command;

/// Compile a typed Axiom module to an executable
pub fn compile(module: &TypedModule, output: &Path) -> Result<()> {
    // Verify main function exists
    if !module.functions.iter().any(|f| f.name == "main") {
        return Err(AxiomError::type_error(
            ErrorKind::CodegenFailure,
            "no main function found",
            None,
        ));
    }

    let mut flag_builder = settings::builder();
    flag_builder.set("opt_level", "speed").map_err(|e| {
        AxiomError::type_error(
            ErrorKind::CodegenFailure,
            format!("failed to set opt level: {e}"),
            None,
        )
    })?;

    let isa_builder = cranelift_native::builder().map_err(|e| {
        AxiomError::type_error(
            ErrorKind::CodegenFailure,
            format!("failed to create ISA builder: {e}"),
            None,
        )
    })?;

    let isa = isa_builder
        .finish(settings::Flags::new(flag_builder))
        .map_err(|e| {
            AxiomError::type_error(
                ErrorKind::CodegenFailure,
                format!("failed to create ISA: {e}"),
                None,
            )
        })?;

    let obj_builder =
        ObjectBuilder::new(isa, "axiom_module", cranelift_module::default_libcall_names())
            .map_err(|e| {
                AxiomError::type_error(
                    ErrorKind::CodegenFailure,
                    format!("failed to create object builder: {e}"),
                    None,
                )
            })?;

    let mut obj_module = ObjectModule::new(obj_builder);
    let mut func_map: HashMap<String, FuncId> = HashMap::new();

    // First pass: declare all functions
    for func in &module.functions {
        let call_conv = default_call_conv();
        let mut sig = Signature::new(call_conv);
        sig.returns.push(AbiParam::new(cl_types::I64));

        for (_, param_ty) in &func.params {
            let ty = cranelift_type(param_ty)?;
            sig.params.push(AbiParam::new(ty));
        }

        let name = if func.name == "main" {
            "axiom_main"
        } else {
            &func.name
        };

        let linkage = if func.name == "main" {
            Linkage::Export
        } else {
            Linkage::Local
        };

        let func_id = obj_module
            .declare_function(name, linkage, &sig)
            .map_err(|e| {
                AxiomError::type_error(
                    ErrorKind::CodegenFailure,
                    format!("failed to declare function {}: {e}", func.name),
                    None,
                )
            })?;

        func_map.insert(func.name.clone(), func_id);
    }

    // Second pass: define all function bodies
    for func in &module.functions {
        let func_id = func_map[&func.name];
        compile_function(&mut obj_module, &func_map, func, func_id)?;
    }

    create_c_main(&mut obj_module)?;

    let obj_product = obj_module.finish();
    let obj_path = output.with_extension("o");

    std::fs::write(
        &obj_path,
        obj_product.emit().map_err(|e| {
            AxiomError::type_error(
                ErrorKind::CodegenFailure,
                format!("failed to emit object file: {e}"),
                None,
            )
        })?,
    )
    .map_err(|e| {
        AxiomError::type_error(
            ErrorKind::CodegenFailure,
            format!("failed to write object file: {e}"),
            None,
        )
    })?;

    link_executable(&obj_path, output)?;
    let _ = std::fs::remove_file(&obj_path);

    Ok(())
}

fn compile_function(
    module: &mut ObjectModule,
    func_map: &HashMap<String, FuncId>,
    func: &TypedFn,
    func_id: FuncId,
) -> Result<()> {
    let call_conv = default_call_conv();
    let mut sig = Signature::new(call_conv);
    sig.returns.push(AbiParam::new(cl_types::I64));

    for (_, param_ty) in &func.params {
        let ty = cranelift_type(param_ty)?;
        sig.params.push(AbiParam::new(ty));
    }

    let mut ctx = Context::new();
    ctx.func.signature = sig;
    ctx.func.name = UserFuncName::user(0, func_id.as_u32());

    let mut fn_builder_ctx = FunctionBuilderContext::new();
    let mut builder = FunctionBuilder::new(&mut ctx.func, &mut fn_builder_ctx);

    let entry_block = builder.create_block();
    builder.append_block_params_for_function_params(entry_block);
    builder.switch_to_block(entry_block);
    builder.seal_block(entry_block);

    let mut var_map = HashMap::new();
    let mut next_var: u32 = 0;

    for (i, (param_name, _)) in func.params.iter().enumerate() {
        let var = Variable::from_u32(next_var);
        next_var += 1;
        let param_val = builder.block_params(entry_block)[i];
        builder.declare_var(var, cl_types::I64);
        builder.def_var(var, param_val);
        var_map.insert(param_name.clone(), var);
    }

    let result = compile_expr(
        &mut builder,
        module,
        func_map,
        &func.body,
        &mut var_map,
        &mut next_var,
    )?;
    builder.ins().return_(&[result]);
    builder.finalize();

    module.define_function(func_id, &mut ctx).map_err(|e| {
        AxiomError::type_error(
            ErrorKind::CodegenFailure,
            format!("failed to define function: {e}"),
            None,
        )
    })?;

    module.clear_context(&mut ctx);
    Ok(())
}

fn create_c_main(module: &mut ObjectModule) -> Result<()> {
    let call_conv = default_call_conv();

    let mut axiom_sig = Signature::new(call_conv);
    axiom_sig.returns.push(AbiParam::new(cl_types::I64));
    let axiom_main_id = module
        .declare_function("axiom_main", Linkage::Import, &axiom_sig)
        .map_err(|e| {
            AxiomError::type_error(
                ErrorKind::CodegenFailure,
                format!("failed to declare axiom_main: {e}"),
                None,
            )
        })?;

    let mut main_sig = Signature::new(call_conv);
    main_sig.returns.push(AbiParam::new(cl_types::I32));
    let main_id = module
        .declare_function("main", Linkage::Export, &main_sig)
        .map_err(|e| {
            AxiomError::type_error(
                ErrorKind::CodegenFailure,
                format!("failed to declare main: {e}"),
                None,
            )
        })?;

    let mut ctx = Context::new();
    ctx.func.signature = main_sig;
    ctx.func.name = UserFuncName::user(0, main_id.as_u32());

    let mut fn_builder_ctx = FunctionBuilderContext::new();
    let mut builder = FunctionBuilder::new(&mut ctx.func, &mut fn_builder_ctx);

    let entry_block = builder.create_block();
    builder.switch_to_block(entry_block);
    builder.seal_block(entry_block);

    let axiom_main_ref = module.declare_func_in_func(axiom_main_id, &mut builder.func);
    let call = builder.ins().call(axiom_main_ref, &[]);
    let result = builder.inst_results(call)[0];
    let result_i32 = builder.ins().ireduce(cl_types::I32, result);

    builder.ins().return_(&[result_i32]);
    builder.finalize();

    module.define_function(main_id, &mut ctx).map_err(|e| {
        AxiomError::type_error(
            ErrorKind::CodegenFailure,
            format!("failed to define main: {e}"),
            None,
        )
    })?;

    module.clear_context(&mut ctx);
    Ok(())
}

fn compile_expr(
    builder: &mut FunctionBuilder,
    module: &mut ObjectModule,
    func_map: &HashMap<String, FuncId>,
    expr: &TypedExpr,
    var_map: &mut HashMap<String, Variable>,
    next_var: &mut u32,
) -> Result<cranelift_codegen::ir::Value> {
    match &expr.kind {
        TypedExprKind::IntLit(n) => Ok(builder.ins().iconst(cl_types::I64, *n)),

        TypedExprKind::BoolLit(b) => {
            Ok(builder.ins().iconst(cl_types::I64, if *b { 1 } else { 0 }))
        }

        TypedExprKind::Var(name) => {
            let var = var_map.get(name).ok_or_else(|| {
                AxiomError::type_error(
                    ErrorKind::CodegenFailure,
                    format!("unbound variable in codegen: {name}"),
                    None,
                )
            })?;
            Ok(builder.use_var(*var))
        }

        TypedExprKind::App(func_expr, args) => {
            // Extract function name from the Var expression
            let func_name = match &func_expr.kind {
                TypedExprKind::Var(name) => name,
                _ => {
                    return Err(AxiomError::type_error(
                        ErrorKind::CodegenFailure,
                        "function application only supports direct function calls",
                        None,
                    ))
                }
            };

            // Look up the function ID
            let callee_id = func_map.get(func_name).ok_or_else(|| {
                AxiomError::type_error(
                    ErrorKind::CodegenFailure,
                    format!("unknown function in call: {func_name}"),
                    None,
                )
            })?;

            // Declare the function reference in the current function
            let callee_ref = module.declare_func_in_func(*callee_id, builder.func);

            // Compile all argument expressions
            let mut arg_vals = Vec::new();
            for arg in args {
                let val = compile_expr(builder, module, func_map, arg, var_map, next_var)?;
                arg_vals.push(val);
            }

            // Generate the call instruction
            let call = builder.ins().call(callee_ref, &arg_vals);

            // Return the first result value
            Ok(builder.inst_results(call)[0])
        }

        TypedExprKind::BinOp(op, lhs, rhs) => {
            let lhs_val = compile_expr(builder, module, func_map, lhs, var_map, next_var)?;
            let rhs_val = compile_expr(builder, module, func_map, rhs, var_map, next_var)?;

            match op {
                BinOp::Add => Ok(builder.ins().iadd(lhs_val, rhs_val)),
                BinOp::Sub => Ok(builder.ins().isub(lhs_val, rhs_val)),
                BinOp::Mul => Ok(builder.ins().imul(lhs_val, rhs_val)),
                BinOp::Div => Ok(builder.ins().sdiv(lhs_val, rhs_val)),
                BinOp::Eq => {
                    let cmp = builder.ins().icmp(
                        cranelift_codegen::ir::condcodes::IntCC::Equal,
                        lhs_val,
                        rhs_val,
                    );
                    Ok(builder.ins().uextend(cl_types::I64, cmp))
                }
                BinOp::NotEq => {
                    let cmp = builder.ins().icmp(
                        cranelift_codegen::ir::condcodes::IntCC::NotEqual,
                        lhs_val,
                        rhs_val,
                    );
                    Ok(builder.ins().uextend(cl_types::I64, cmp))
                }
                BinOp::Lt => {
                    let cmp = builder.ins().icmp(
                        cranelift_codegen::ir::condcodes::IntCC::SignedLessThan,
                        lhs_val,
                        rhs_val,
                    );
                    Ok(builder.ins().uextend(cl_types::I64, cmp))
                }
                BinOp::Gt => {
                    let cmp = builder.ins().icmp(
                        cranelift_codegen::ir::condcodes::IntCC::SignedGreaterThan,
                        lhs_val,
                        rhs_val,
                    );
                    Ok(builder.ins().uextend(cl_types::I64, cmp))
                }
                BinOp::LtEq => {
                    let cmp = builder.ins().icmp(
                        cranelift_codegen::ir::condcodes::IntCC::SignedLessThanOrEqual,
                        lhs_val,
                        rhs_val,
                    );
                    Ok(builder.ins().uextend(cl_types::I64, cmp))
                }
                BinOp::GtEq => {
                    let cmp = builder.ins().icmp(
                        cranelift_codegen::ir::condcodes::IntCC::SignedGreaterThanOrEqual,
                        lhs_val,
                        rhs_val,
                    );
                    Ok(builder.ins().uextend(cl_types::I64, cmp))
                }
                BinOp::And => Ok(builder.ins().band(lhs_val, rhs_val)),
            }
        }

        TypedExprKind::If(cond, then_expr, else_expr) => {
            let cond_val = compile_expr(builder, module, func_map, cond, var_map, next_var)?;

            let then_block = builder.create_block();
            let else_block = builder.create_block();
            let merge_block = builder.create_block();
            builder.append_block_param(merge_block, cl_types::I64);

            builder
                .ins()
                .brif(cond_val, then_block, &[], else_block, &[]);

            builder.switch_to_block(then_block);
            builder.seal_block(then_block);
            let then_val = compile_expr(builder, module, func_map, then_expr, var_map, next_var)?;
            builder.ins().jump(merge_block, &[then_val]);

            builder.switch_to_block(else_block);
            builder.seal_block(else_block);
            let else_val = compile_expr(builder, module, func_map, else_expr, var_map, next_var)?;
            builder.ins().jump(merge_block, &[else_val]);

            builder.switch_to_block(merge_block);
            builder.seal_block(merge_block);

            Ok(builder.block_params(merge_block)[0])
        }

        TypedExprKind::Let(name, value, body) => {
            let value_val = compile_expr(builder, module, func_map, value, var_map, next_var)?;

            let var = Variable::from_u32(*next_var);
            *next_var += 1;

            builder.declare_var(var, cl_types::I64);
            builder.def_var(var, value_val);
            var_map.insert(name.clone(), var);

            let result = compile_expr(builder, module, func_map, body, var_map, next_var)?;
            var_map.remove(name);

            Ok(result)
        }

        TypedExprKind::Unit => Ok(builder.ins().iconst(cl_types::I64, 0)),

        other => Err(AxiomError::type_error(
            ErrorKind::CodegenFailure,
            format!("unsupported expression in codegen: {other:?}"),
            None,
        )),
    }
}

fn cranelift_type(ty: &Type) -> Result<cranelift_codegen::ir::Type> {
    match ty {
        Type::Int => Ok(cl_types::I64),
        Type::Bool => Ok(cl_types::I64), // bools are i64 in our ABI for simplicity
        Type::Unit => Ok(cl_types::I64),
        _ => Err(AxiomError::type_error(
            ErrorKind::CodegenFailure,
            format!("unsupported type in codegen: {ty}"),
            None,
        )),
    }
}

fn default_call_conv() -> CallConv {
    if cfg!(target_os = "windows") {
        CallConv::WindowsFastcall
    } else {
        CallConv::SystemV
    }
}

fn find_msvc_linker() -> Option<std::path::PathBuf> {
    // 1. Explicit env var
    if let Ok(path) = std::env::var("MSVC_LINK") {
        let p = std::path::PathBuf::from(path);
        if p.exists() {
            return Some(p);
        }
    }

    // 2. Derive from VCToolsInstallDir
    if let Ok(dir) = std::env::var("VCToolsInstallDir") {
        let p = std::path::PathBuf::from(dir)
            .join("bin")
            .join("Hostx64")
            .join("x64")
            .join("link.exe");
        if p.exists() {
            return Some(p);
        }
    }

    // 3. Known default path
    let default = std::path::PathBuf::from(
        r"C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Tools\MSVC\14.44.35207\bin\Hostx64\x64\link.exe",
    );
    if default.exists() {
        return Some(default);
    }

    None
}

fn link_executable(obj_path: &Path, output: &Path) -> Result<()> {
    let linker_output = if cfg!(target_os = "windows") {
        // Try to find MSVC link.exe
        if let Some(linker_path) = find_msvc_linker() {
            let out_arg = format!("/OUT:{}", output.display());
            let result = Command::new(&linker_path)
                .args([
                    &out_arg,
                    "/ENTRY:main",
                    "/SUBSYSTEM:CONSOLE",
                    &obj_path.display().to_string(),
                    "msvcrt.lib",
                    "legacy_stdio_definitions.lib",
                ])
                .output();

            match result {
                Ok(o) if o.status.success() => return Ok(()),
                Ok(o) => {
                    let stdout = String::from_utf8_lossy(&o.stdout);
                    let stderr = String::from_utf8_lossy(&o.stderr);
                    return Err(AxiomError::type_error(
                        ErrorKind::LinkFailure,
                        format!("MSVC linker failed:\nstdout: {stdout}\nstderr: {stderr}"),
                        None,
                    ));
                }
                Err(e) => {
                    return Err(AxiomError::type_error(
                        ErrorKind::LinkFailure,
                        format!("failed to run MSVC linker: {e}"),
                        None,
                    ));
                }
            }
        }

        // Fallback to gcc if MSVC linker not found
        Command::new("gcc")
            .args([
                "-o",
                &output.display().to_string(),
                &obj_path.display().to_string(),
            ])
            .output()
            .map_err(|e| {
                AxiomError::type_error(
                    ErrorKind::LinkFailure,
                    format!(
                        "No MSVC linker found and gcc failed: {e}\n\
                         To use MSVC linker, either:\n\
                         1. Set MSVC_LINK environment variable to the full path of link.exe\n\
                         2. Install Visual Studio Build Tools with C++ workload\n\
                         3. Run from a Visual Studio Developer Command Prompt"
                    ),
                    None,
                )
            })?
    } else {
        Command::new("cc")
            .args([
                "-o",
                &output.display().to_string(),
                &obj_path.display().to_string(),
            ])
            .output()
            .map_err(|e| {
                AxiomError::type_error(
                    ErrorKind::LinkFailure,
                    format!("failed to run linker: {e}"),
                    None,
                )
            })?
    };

    if !linker_output.status.success() {
        let stderr = String::from_utf8_lossy(&linker_output.stderr);
        return Err(AxiomError::type_error(
            ErrorKind::LinkFailure,
            format!("linker failed: {stderr}"),
            None,
        ));
    }

    Ok(())
}
