use clap::{Parser, Subcommand};
use std::path::PathBuf;
use std::process;

#[derive(Parser)]
#[command(name = "axiom")]
#[command(about = "Axiom: Universal Agent Communication Language")]
#[command(version)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Type-check an Axiom source file without compiling
    Check {
        /// Path to the .ax source file
        file: PathBuf,
    },
    /// Compile an Axiom source file to a native binary
    Build {
        /// Path to the .ax source file
        file: PathBuf,
        /// Output binary path
        #[arg(short, long)]
        output: Option<PathBuf>,
    },
    /// Type-check and run an Axiom program
    Run {
        /// Path to the .ax source file
        file: PathBuf,
    },
}

fn main() {
    let cli = Cli::parse();

    let result = match cli.command {
        Command::Check { file } => cmd_check(&file),
        Command::Build { file, output } => cmd_build(&file, output.as_deref()),
        Command::Run { file } => cmd_run(&file),
    };

    if let Err(e) = result {
        eprintln!("error: {e}");
        process::exit(1);
    }
}

fn cmd_check(file: &std::path::Path) -> Result<(), Box<dyn std::error::Error>> {
    let source = std::fs::read_to_string(file)?;
    let tokens = axiom::lexer::lex(&source, file.to_string_lossy().as_ref())?;
    let ast = axiom::parser::parse(tokens, file.to_string_lossy().as_ref())?;
    axiom::types::check_module(&ast)?;
    eprintln!("OK: {}", file.display());
    Ok(())
}

fn cmd_build(
    file: &std::path::Path,
    output: Option<&std::path::Path>,
) -> Result<(), Box<dyn std::error::Error>> {
    let source = std::fs::read_to_string(file)?;
    let tokens = axiom::lexer::lex(&source, file.to_string_lossy().as_ref())?;
    let ast = axiom::parser::parse(tokens, file.to_string_lossy().as_ref())?;
    let typed_ast = axiom::types::check_module(&ast)?;
    let default_output = PathBuf::from("a.exe");
    let output_path = output.unwrap_or(&default_output);
    axiom::codegen::compile(&typed_ast, output_path)?;
    eprintln!("Compiled: {}", output_path.display());
    Ok(())
}

fn cmd_run(file: &std::path::Path) -> Result<(), Box<dyn std::error::Error>> {
    let dir = std::env::temp_dir();
    let tmp_path = dir.join("axiom_run.exe");
    cmd_build(file, Some(&tmp_path))?;
    let status = std::process::Command::new(&tmp_path).status()?;
    process::exit(status.code().unwrap_or(1));
}
