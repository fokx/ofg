use std::process::ExitCode;

use clap::Parser;
use ofg::cli::Cli;

fn main() -> ExitCode {
    let cli = Cli::parse();
    match ofg::run(cli) {
        Ok(code) => ExitCode::from(code),
        Err(err) => {
            eprintln!("ofg: {err}");
            ExitCode::from(2)
        }
    }
}
