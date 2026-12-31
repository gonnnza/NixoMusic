#![forbid(unsafe_code)]

mod args;
mod errors;
mod output;

use clap::Parser;
use nixomusic_app::usecases::audit::audit;
use nixomusic_app::usecases::info::get_track_info;
use nixomusic_app::usecases::inspect::InspectUseCase;
use nixomusic_app::usecases::list::list_tracks;
use nixomusic_app::usecases::scan::{ScanOptions, ScanUseCase};
use nixomusic_catalog::{CatalogDb, TrackFilter};
use nixomusic_core::DomainError;
use nixomusic_io::{Config, LocalFileMetadataProvider};
use tracing_subscriber::EnvFilter;

use crate::args::{Cli, Commands, ConfigAction};

#[tokio::main]
async fn main() {
    let cli = Cli::parse();
    init_tracing(cli.verbose, cli.quiet);

    let code = match dispatch(&cli) {
        Ok(code) => code,
        Err(err) => {
            errors::report_error(cli.format, &err);
            err.exit_code()
        }
    };
    std::process::exit(code);
}

fn dispatch(cli: &Cli) -> Result<i32, DomainError> {
    let provider = LocalFileMetadataProvider;
    match &cli.command {
        Some(Commands::Inspect { path }) => {
            // US1: no abre ni crea base de datos.
            let metadata = InspectUseCase::new(&provider).run(path)?;
            output::print_inspect(cli.format, path, &metadata).map_err(output_error)?;
            Ok(0)
        }
        Some(Commands::Config { action }) => {
            match action {
                ConfigAction::Show => {
                    let mut config = Config::load(cli.config.as_deref())?;
                    config.data_dir = config
                        .database_path(cli.data_dir.as_deref())?
                        .parent()
                        .map(Into::into);
                    let source = cli
                        .config
                        .clone()
                        .or_else(|| Config::default_config_path().filter(|p| p.is_file()));
                    output::print_document(
                        cli.format,
                        &serde_json::json!({
                            "source": source,
                            "included_paths": config.included_paths,
                            "excluded_paths": config.excluded_paths,
                            "min_duration_secs": config.min_duration_secs,
                            "data_dir": config.data_dir,
                        }),
                    )
                    .map_err(output_error)?;
                }
                ConfigAction::Init { path } => {
                    let path = path
                        .clone()
                        .or_else(|| cli.config.clone())
                        .or_else(Config::default_config_path)
                        .ok_or_else(|| {
                            DomainError::ConfigError(
                                "cannot determine configuration path; pass --config".into(),
                            )
                        })?;
                    let created = Config::default().save_example(&path)?;
                    output::print_document(
                        cli.format,
                        &serde_json::json!({"path": path, "created": created}),
                    )
                    .map_err(output_error)?;
                }
            }
            Ok(0)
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
                    output::print_scan(cli.format, &stats).map_err(output_error)?;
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
                    output::print_list(cli.format, &tracks).map_err(output_error)?;
                }
                Commands::Info { id_or_path } => {
                    let detail = get_track_info(&db, id_or_path)?;
                    let detail = detail.ok_or_else(|| {
                        DomainError::StorageError(format!("track not found: {id_or_path}"))
                    })?;
                    output::print_info(cli.format, &detail).map_err(output_error)?;
                }
                Commands::Audit {
                    path,
                    fail_on_issues,
                } => {
                    let report = audit(&db, path.as_deref())?;
                    output::print_audit(cli.format, &report).map_err(output_error)?;
                    return Ok(i32::from(*fail_on_issues && !report.issues.is_empty()));
                }
                Commands::Inspect { .. } | Commands::Config { .. } => unreachable!("handled above"),
            }
            Ok(0)
        }
        None => {
            // Hasta US4, sin subcomando se muestra la ayuda.
            use clap::CommandFactory;
            Cli::command().print_help().expect("print help");
            println!();
            Ok(0)
        }
    }
}

fn output_error(err: serde_json::Error) -> DomainError {
    DomainError::StorageError(format!("output error: {err}"))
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
        .with_writer(std::io::stderr)
        .with_target(false)
        .without_time()
        .init();
}
