#![forbid(unsafe_code)]

mod args;
mod errors;
mod output;

use clap::Parser;
use nixomusic_app::usecases::info::get_track_info;
use nixomusic_app::usecases::inspect::InspectUseCase;
use nixomusic_app::usecases::list::list_tracks;
use nixomusic_app::usecases::scan::{ScanOptions, ScanUseCase};
use nixomusic_catalog::{CatalogDb, TrackFilter};
use nixomusic_core::DomainError;
use nixomusic_io::{Config, LocalFileMetadataProvider};
use tracing_subscriber::EnvFilter;

use crate::args::{Cli, Commands};

#[tokio::main]
async fn main() {
    let cli = Cli::parse();
    init_tracing(cli.verbose, cli.quiet);

    let code = match dispatch(&cli) {
        Ok(()) => 0,
        Err(err) => {
            errors::report_error(cli.format, &err);
            err.exit_code()
        }
    };
    std::process::exit(code);
}

fn dispatch(cli: &Cli) -> Result<(), DomainError> {
    let provider = LocalFileMetadataProvider;
    match &cli.command {
        Some(Commands::Inspect { path }) => {
            // US1: no abre ni crea base de datos.
            let metadata = InspectUseCase::new(&provider).run(path)?;
            output::print_inspect(cli.format, path, &metadata)
                .map_err(|e| DomainError::StorageError(format!("output error: {e}")))
        }
        Some(command) => {
            let config = Config::load(cli.config.as_deref())?;
            let db_path = config.database_path(cli.data_dir.as_deref())?;
            let db = CatalogDb::open(&db_path)?;
            match command {
                Commands::Scan {
                    paths,
                    exclude,
                    min_duration_secs,
                    dry_run,
                } => {
                    let options = ScanOptions {
                        roots: paths,
                        config: &config,
                        extra_excludes: exclude,
                        extra_min_duration: *min_duration_secs,
                        dry_run: *dry_run,
                    };
                    let stats = ScanUseCase::new(&provider, &db).run(options)?;
                    output::print_scan(cli.format, &stats)
                        .map_err(|e| DomainError::StorageError(format!("output error: {e}")))
                }
                Commands::List {
                    artist,
                    album,
                    title,
                    missing,
                    limit,
                    offset,
                    sort,
                } => {
                    let filter = TrackFilter {
                        artist: artist.clone(),
                        album: album.clone(),
                        title: title.clone(),
                        missing: missing.clone(),
                        limit: *limit,
                        offset: *offset,
                        sort: sort.clone(),
                    };
                    let tracks = list_tracks(&db, &filter)?;
                    output::print_list(cli.format, &tracks)
                        .map_err(|e| DomainError::StorageError(format!("output error: {e}")))
                }
                Commands::Info { id_or_path } => {
                    let detail = get_track_info(&db, id_or_path)?;
                    match detail {
                        Some(detail) => output::print_info(cli.format, &detail)
                            .map_err(|e| DomainError::StorageError(format!("output error: {e}"))),
                        None => Err(DomainError::StorageError(format!(
                            "track not found: {id_or_path}"
                        ))),
                    }
                }
                Commands::Inspect { .. } => unreachable!("handled above"),
            }
        }
        None => {
            // Hasta US4, sin subcomando se muestra la ayuda.
            use clap::CommandFactory;
            Cli::command().print_help().expect("print help");
            println!();
            Ok(())
        }
    }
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
