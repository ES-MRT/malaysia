mod cli;
mod firefox;
mod gtk3;
mod location;
mod portal;
mod qt;
mod server;
mod tools;
mod window_controls;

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
