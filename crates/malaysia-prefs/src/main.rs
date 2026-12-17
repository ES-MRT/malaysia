mod cli;
mod domains;
mod portal;
mod server;

use std::process::ExitCode;

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    if !arguments.is_empty() {
        return cli::run(&arguments);
    }
    tracing_subscriber::fmt::init();
    match server::run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            tracing::error!(%error, "the preferences are no longer served");
            ExitCode::FAILURE
        }
    }
}
