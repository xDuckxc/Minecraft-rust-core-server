use std::process::ExitCode;

use mc_server::cli;
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> ExitCode {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .init();

    let args: Vec<String> = std::env::args().skip(1).collect();
    let invocation = match cli::parse_args(&args, &|key| std::env::var(key).ok()) {
        Ok(invocation) => invocation,
        Err(err) => {
            eprintln!("error: {err}\n{}", cli::USAGE_HINT);
            return ExitCode::from(2);
        }
    };
    match cli::run(invocation).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("error: {err}");
            ExitCode::from(1)
        }
    }
}
