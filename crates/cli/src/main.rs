#![forbid(unsafe_code)]

mod args;
mod downloads;
mod errors;
mod output;
mod plugins;
mod remote;
mod tui;

use std::io::IsTerminal;
use std::path::Path;

use clap::{CommandFactory, Parser};
use nixomusic_app::usecases::audit::audit;
use nixomusic_app::usecases::info::get_track_info;
use nixomusic_app::usecases::inspect::InspectUseCase;
use nixomusic_app::usecases::list::list_tracks;
use nixomusic_app::usecases::scan::{ScanOptions, ScanUseCase};
use nixomusic_catalog::{CatalogDb, TrackFilter};
use nixomusic_core::DomainError;
use nixomusic_io::{Config, LocalFileMetadataProvider};
use tracing_subscriber::EnvFilter;

use crate::args::{Cli, Commands, ConfigAction, OutputFormat};

#[tokio::main]
async fn main() -> std::process::ExitCode {
    let cli = Cli::parse();
    if cli.format == OutputFormat::Human {
        init_tracing(cli.verbose, cli.quiet);
    }

    let format = cli.format;
    let result = if let Some(Commands::Play { path }) = &cli.command {
        let entry = nixomusic_core::queue::QueueEntry {
            path: path.clone(),
            title: Path::new(path)
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string(),
            artists: Vec::new(),
            duration_secs: 180, // default
            is_streaming: false,
        };
        play(&entry).await
    } else if matches!(
        &cli.command,
        Some(Commands::Metadata { .. } | Commands::Download { .. } | Commands::Plugin { .. })
    ) {
        tokio::task::spawn_blocking(move || dispatch(&cli))
            .await
            .unwrap_or_else(|err| Err(DomainError::StorageError(err.to_string())))
    } else if cli.command.is_none()
        && tui::should_launch(
            std::io::stdin().is_terminal(),
            std::io::stdout().is_terminal(),
            std::env::var_os("NO_COLOR").as_deref(),
        )
    {
        tui::run(cli.config.clone(), cli.data_dir.clone())
            .await
            .map(|()| 0)
    } else {
        dispatch(&cli)
    };
    let code = match result {
        Ok(code) => code,
        Err(err) => {
            errors::report_error(format, &err);
            err.exit_code()
        }
    };
    std::process::ExitCode::from(code as u8)
}

async fn play(entry: &nixomusic_core::queue::QueueEntry) -> Result<i32, DomainError> {
    let interrupt = tokio::signal::ctrl_c();
    tokio::pin!(interrupt);
    let mut attempt: u32 = 0;

    loop {
        attempt = attempt.saturating_add(1);
        let playback = match nixomusic_io::playback::LocalPlayback::start(entry) {
            Ok(playback) => playback,
            Err(error) => {
                eprintln!("{error}. Reintentando ({attempt})...");
                let wait = retry_delay(attempt);
                tokio::select! {
                    _ = tokio::time::sleep(wait) => continue,
                    result = &mut interrupt => {
                        result.map_err(|error| DomainError::StorageError(error.to_string()))?;
                        return Ok(130);
                    }
                }
            }
        };

        let mut ticks = tokio::time::interval(std::time::Duration::from_millis(40));
        let failed = loop {
            tokio::select! {
                _ = ticks.tick() => {
                    if playback.has_failed() {
                        break Some(
                            playback
                                .failure_message()
                                .unwrap_or("Se perdió la salida de audio.")
                                .to_owned(),
                        );
                    }
                    if playback.is_finished() {
                        return Ok(0);
                    }
                }
                result = &mut interrupt => {
                    result.map_err(|error| DomainError::StorageError(error.to_string()))?;
                    return Ok(130);
                }
            }
        };

        if let Some(message) = failed {
            eprintln!("{message} Reintentando ({attempt})...");
            let wait = retry_delay(attempt);
            tokio::select! {
                _ = tokio::time::sleep(wait) => {}
                result = &mut interrupt => {
                    result.map_err(|error| DomainError::StorageError(error.to_string()))?;
                    return Ok(130);
                }
            }
        }
    }
}

fn retry_delay(attempt: u32) -> std::time::Duration {
    let secs = match attempt {
        0 | 1 => 1,
        2 => 2,
        3 => 4,
        _ => 5,
    };
    std::time::Duration::from_secs(secs)
}

fn dispatch(cli: &Cli) -> Result<i32, DomainError> {
    let provider = LocalFileMetadataProvider;
    match &cli.command {
        Some(Commands::Inspect { path, artwork_out }) => {
            // US1: no abre ni crea base de datos.
            let metadata = InspectUseCase::new(&provider).run(path)?;
            let artwork = artwork_out
                .as_deref()
                .map(|dest| nixomusic_io::local_metadata::extract_artwork(path, dest))
                .transpose()?
                .flatten();
            output::print_inspect(cli.format, path, &metadata, artwork.as_ref())
                .map_err(output_error)?;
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
                            "external_downloader": config.external_downloader,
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
        Some(Commands::Metadata { action }) => remote::dispatch(cli, action),
        Some(Commands::Download { action }) => downloads::dispatch(cli, action),
        Some(Commands::Plugin { action }) => plugins::dispatch(cli, action),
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

                    sort,
                } => {
                    let filter = TrackFilter {
                        offset: Some(0),
                        artist: artist.clone(),
                        album: album.clone(),
                        title: title.clone(),
                        missing: missing.clone(),
                        limit: *limit,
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
                Commands::Inspect { .. }
                | Commands::Config { .. }
                | Commands::Play { .. }
                | Commands::Metadata { .. }
                | Commands::Download { .. }
                | Commands::Plugin { .. } => {
                    unreachable!("handled above")
                }
            }
            Ok(0)
        }
        None => {
            Cli::command()
                .print_help()
                .map_err(|e| DomainError::StorageError(e.to_string()))?;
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
