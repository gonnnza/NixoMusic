use nixomusic_app::usecases::info::get_track_info;
use nixomusic_catalog::CatalogDb;
use nixomusic_core::{
    DomainError,
    online_metadata::{RemoteMetadataProvider, matches_track},
};
use nixomusic_io::{
    Config,
    innertube::Innertube,
    online_metadata::{MusicBrainz, YouTube},
    ytdlp::YtDlp,
};

use crate::{
    args::{Cli, MetadataAction, RemoteProvider},
    output,
};

pub(crate) fn dispatch(cli: &Cli, action: &MetadataAction) -> Result<i32, DomainError> {
    let (provider, query, limit, track) = match action {
        MetadataAction::Search {
            provider,
            query,
            limit,
        } => (*provider, query.clone(), *limit, None),
        MetadataAction::Match {
            provider,
            id_or_path,
            limit,
        } => {
            let config = Config::load(cli.config.as_deref())?;
            let db = CatalogDb::open(&config.database_path(cli.data_dir.as_deref())?)?;
            let track = get_track_info(&db, id_or_path)?.ok_or_else(|| {
                DomainError::ConfigError("pista no encontrada en el catálogo".into())
            })?;
            if track
                .summary
                .missing_tags
                .iter()
                .any(|tag| tag == "missing_title")
            {
                return Err(DomainError::ConfigError(
                    "la pista no tiene un título etiquetado; usá metadata search".into(),
                ));
            }
            (
                *provider,
                track.summary.title.clone(),
                *limit,
                Some(track.summary),
            )
        }
    };
    let query = query.trim();
    if query.is_empty() || query.chars().count() > 240 || query.chars().any(char::is_control) {
        return Err(DomainError::ConfigError(
            "la consulta debe tener de 1 a 240 caracteres imprimibles".into(),
        ));
    }
    let provider: Box<dyn RemoteMetadataProvider> = match provider {
        RemoteProvider::Musicbrainz => Box::new(MusicBrainz::new()?),
        RemoteProvider::Youtube => Box::new(YouTube::from_env()?),
        RemoteProvider::Ytmusic => Box::new(YtDlp::default()),
        RemoteProvider::Innertube => Box::new(Innertube::new()?),
    };
    let candidates = provider.search(query, limit)?;
    let result = if let Some(track) = track {
        let mut matches = candidates.iter().filter(|candidate| {
            matches_track(
                candidate,
                &track.title,
                &track.artists,
                track.album.as_deref(),
                track.duration_secs,
            )
        });
        let first = matches.next();
        let suggestion = first.filter(|_| matches.next().is_none());
        serde_json::json!({ "track_id": track.id, "suggestion": suggestion, "candidates": candidates })
    } else {
        serde_json::json!({ "candidates": candidates })
    };
    output::print_document(cli.format, &result)
        .map_err(|e| DomainError::StorageError(format!("output error: {e}")))?;
    Ok(0)
}
