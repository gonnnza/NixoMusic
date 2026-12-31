#![forbid(unsafe_code)]

mod args;
mod errors;
mod output;

use clap::Parser;
use nixomusic_app::usecases::inspect::InspectUseCase;
use nixomusic_io::LocalFileMetadataProvider;
use tracing_subscriber::EnvFilter;

use crate::args::{Cli, Commands};

#[tokio::main]
async fn main() {
    let cli = Cli::parse();
    init_tracing(cli.verbose, cli.quiet);

    let code = match &cli.command {
        Some(Commands::Inspect { path }) => {
            let provider = LocalFileMetadataProvider;
            match InspectUseCase::new(&provider).run(path) {
                Ok(metadata) => match output::print_inspect(cli.format, path, &metadata) {
                    Ok(()) => 0,
                    Err(err) => {
                        eprintln!("error [OUTPUT_ERROR]: {err}");
                        3
                    }
                },
                Err(err) => {
                    errors::report_error(cli.format, &err);
                    err.exit_code()
                }
            }
        }
        None => {
            // Hasta US4, sin subcomando se muestra la ayuda.
            use clap::CommandFactory;
            Cli::command().print_help().expect("print help");
            println!();
            0
        }
    };
    std::process::exit(code);
}

fn init_tracing(verbose: bool, quiet: bool) {
    let default = if quiet {
        "error"
    } else if verbose {
        "debug"
    } else {
        "error"
    };
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new(default));
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_target(false)
        .without_time()
        .init();
}
