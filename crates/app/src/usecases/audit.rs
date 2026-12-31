use std::collections::HashMap;
use std::path::Path;

use nixomusic_catalog::{CatalogRepository, TrackDetail, TrackFilter};
use nixomusic_core::DomainError;
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct AuditIssue {
    pub code: String,
    pub path: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct AuditReport {
    pub checked: usize,
    pub issues: Vec<AuditIssue>,
}

/// Detecta tags faltantes y posibles duplicados (misma huella, duración ±3 s).
pub fn audit(
    catalog: &dyn CatalogRepository,
    path_prefix: Option<&Path>,
) -> Result<AuditReport, DomainError> {
    let prefix = path_prefix
        .map(|p| {
            p.canonicalize().map_err(|e| {
                DomainError::ConfigError(format!("cannot resolve {}: {e}", p.display()))
            })
        })
        .transpose()?;
    let summaries = catalog.list_tracks(&TrackFilter::default())?;
    let mut details: Vec<TrackDetail> = Vec::new();
    for summary in summaries {
        if let Some(ref pref) = prefix
            && !Path::new(&summary.path).starts_with(pref)
        {
            continue;
        }
        if let Some(detail) = catalog.get_track(&summary.id)? {
            details.push(detail);
        }
    }

    let checked = details.len();
    let mut issues = Vec::new();
    for detail in &details {
        for code in &detail.summary.missing_tags {
            issues.push(AuditIssue {
                code: code.clone(),
                path: detail.summary.path.clone(),
                message: format!("missing metadata tag: {code}"),
            });
        }
    }

    let mut by_fingerprint: HashMap<&str, Vec<&TrackDetail>> = HashMap::new();
    for detail in &details {
        by_fingerprint
            .entry(detail.fingerprint.as_str())
            .or_default()
            .push(detail);
    }
    for group in by_fingerprint.values() {
        if group.len() < 2 {
            continue;
        }
        let mut sorted = group.clone();
        sorted.sort_by_key(|d| d.summary.duration_secs);
        for i in 1..sorted.len() {
            let (prev, cur) = (sorted[i - 1], sorted[i]);
            if prev
                .summary
                .duration_secs
                .abs_diff(cur.summary.duration_secs)
                <= 3
            {
                issues.push(AuditIssue {
                    code: "possible_duplicate".to_string(),
                    path: cur.summary.path.clone(),
                    message: format!("possible duplicate of {}", prev.summary.path),
                });
            }
        }
    }

    issues.sort_by(|a, b| (&a.path, &a.code, &a.message).cmp(&(&b.path, &b.code, &b.message)));
    Ok(AuditReport { checked, issues })
}
