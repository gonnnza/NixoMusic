use std::collections::HashMap;
use std::time::{SystemTime, UNIX_EPOCH};

use nixomusic_core::{DomainError, identity, normalize_text};
use rusqlite::{Connection, OptionalExtension, params};
use unicode_normalization::UnicodeNormalization;

use crate::db::CatalogDb;
use crate::repo::{
    CatalogRepository, FormatInfo, ScanStats, ScannedTrack, TrackDetail, TrackFilter, TrackSummary,
};

type TrackRow = (
    String,
    String,
    Option<String>,
    Option<u16>,
    u32,
    Option<u16>,
    Option<u16>,
    i64,
    i64,
    i64,
    String,
    Option<String>,
    String,
);

fn db_err(err: rusqlite::Error) -> DomainError {
    DomainError::StorageError(err.to_string())
}

fn now_rfc3339() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    // Formato RFC 3339 UTC de segundos, suficiente para orden y auditoría.
    let days = secs / 86_400;
    let rem = secs % 86_400;
    let hour = rem / 3600;
    let min = (rem % 3600) / 60;
    let sec = rem % 60;
    let (year, month, day) = civil_from_days(days as i64);
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{min:02}:{sec:02}Z")
}

fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (y + i64::from(m <= 2), m as u32, d as u32)
}

fn normalize_alias(path: &str) -> String {
    let raw = path.replace('\\', "/");
    raw.nfkc()
        .collect::<String>()
        .to_lowercase()
        .trim()
        .to_string()
}

impl CatalogRepository for CatalogDb {
    fn upsert_scanned(&self, tracks: &[ScannedTrack]) -> Result<ScanStats, DomainError> {
        self.with_conn(|conn| {
            let tx = conn.transaction().map_err(db_err)?;
            let mut stats = ScanStats {
                scanned: tracks.len(),
                ..ScanStats::default()
            };
            let now = now_rfc3339();

            for t in tracks {
                let path_str = t.path.to_string_lossy().to_string();
                let norm_path = normalize_alias(&path_str);
                let canonical: Option<String> = tx
                    .query_row(
                        "SELECT canonical_id FROM local_music_alias WHERE alias_value = ?1",
                        params![norm_path],
                        |r| r.get(0),
                    )
                    .optional()
                    .map_err(db_err)?;
                let id = match canonical {
                    Some(id) => id,
                    None => {
                        // Renombrado sin alias previo: mtime + tamaño + huella de
                        // contenido identifican el mismo archivo (data-model.md).
                        let by_content: Option<String> = tx
                            .query_row(
                                "SELECT id FROM track WHERE fingerprint = ?1
                                 AND date_modified = ?2 AND size_bytes = ?3 LIMIT 1",
                                params![t.fingerprint, t.date_modified, t.size_bytes as i64],
                                |r| r.get(0),
                            )
                            .optional()
                            .map_err(db_err)?;
                        by_content.unwrap_or_else(|| t.id.clone())
                    }
                };

                let existing: Option<(i64, i64, String)> = tx
                    .query_row(
                        "SELECT date_modified, size_bytes, path FROM track WHERE id = ?1",
                        params![id],
                        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                    )
                    .optional()
                    .map_err(db_err)?;

                if let Some((date_modified, size_bytes, old_path)) = existing {
                    if date_modified == t.date_modified
                        && size_bytes == t.size_bytes as i64
                        && old_path == path_str
                    {
                        stats.unchanged += 1;
                        continue;
                    }
                    tx.execute(
                        "UPDATE track SET path=?1, title=?2, title_norm=?3, duration_secs=?4,
                         year=?5, track_number=?6, disc_number=?7, size_bytes=?8,
                         date_modified=?9, missing_tags=?10, fingerprint=?11 WHERE id=?12",
                        params![
                            path_str,
                            t.title,
                            t.title_norm,
                            t.duration_secs,
                            t.year,
                            t.track_number,
                            t.disc_number,
                            t.size_bytes as i64,
                            t.date_modified,
                            serde_json::to_string(&t.missing_tags)
                                .map_err(|e| { DomainError::StorageError(e.to_string()) })?,
                            t.fingerprint,
                            id
                        ],
                    )
                    .map_err(db_err)?;
                    if old_path != path_str {
                        tx.execute(
                            "INSERT OR IGNORE INTO local_music_alias
                             (canonical_id, alias_kind, alias_value, created_at)
                             VALUES (?1, 'path', ?2, ?3)",
                            params![id, normalize_alias(&old_path), now],
                        )
                        .map_err(db_err)?;
                    }
                    stats.updated += 1;
                } else {
                    tx.execute(
                        "INSERT INTO track (id, path, title, title_norm, duration_secs, year,
                         track_number, disc_number, size_bytes, date_modified, is_local,
                         date_added, missing_tags, fingerprint)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, 1, ?11, ?12, ?13)",
                        params![
                            id,
                            path_str,
                            t.title,
                            t.title_norm,
                            t.duration_secs,
                            t.year,
                            t.track_number,
                            t.disc_number,
                            t.size_bytes as i64,
                            t.date_modified,
                            now,
                            serde_json::to_string(&t.missing_tags)
                                .map_err(|e| DomainError::StorageError(e.to_string()))?,
                            t.fingerprint
                        ],
                    )
                    .map_err(db_err)?;
                    stats.inserted += 1;
                }

                tx.execute(
                    "INSERT OR IGNORE INTO local_music_alias
                     (canonical_id, alias_kind, alias_value, created_at)
                     VALUES (?1, 'path', ?2, ?3)",
                    params![id, norm_path, now],
                )
                .map_err(db_err)?;

                upsert_format(&tx, &id, &t.format)?;
                upsert_artists(&tx, &id, &t.artists)?;
                upsert_album(&tx, &id, t.album.as_deref(), t.disc_number, t.track_number)?;
            }
            tx.commit().map_err(db_err)?;
            Ok(stats)
        })
    }

    fn prune_missing(&self, present_ids: &[String]) -> Result<usize, DomainError> {
        self.with_conn(|conn| {
            let tx = conn.transaction().map_err(db_err)?;
            tx.execute("CREATE TEMP TABLE present_ids (id TEXT PRIMARY KEY)", [])
                .map_err(db_err)?;
            for chunk in present_ids.chunks(500) {
                let marks = vec!["(?)"; chunk.len()].join(", ");
                let sql = format!("INSERT OR IGNORE INTO present_ids (id) VALUES {marks}");
                let values: Vec<&dyn rusqlite::ToSql> =
                    chunk.iter().map(|s| s as &dyn rusqlite::ToSql).collect();
                tx.execute(&sql, values.as_slice()).map_err(db_err)?;
            }
            let removed = tx
                .execute(
                    "DELETE FROM track WHERE id NOT IN (SELECT id FROM present_ids)",
                    [],
                )
                .map_err(db_err)?;
            tx.execute(
                "DELETE FROM local_music_alias WHERE canonical_id NOT IN (SELECT id FROM track)",
                [],
            )
            .map_err(db_err)?;
            tx.commit().map_err(db_err)?;
            Ok(removed)
        })
    }

    fn list_tracks(&self, filter: &TrackFilter) -> Result<Vec<TrackSummary>, DomainError> {
        self.with_conn(|conn| {
            let mut sql = String::from(
                "SELECT t.id, t.path, t.title, t.year, t.duration_secs, t.missing_tags,
                        al.title, COALESCE(tar.position, 0), ar.name
                 FROM track t
                 LEFT JOIN track_album ta ON ta.track_id = t.id
                 LEFT JOIN album al ON al.id = ta.album_id
                 LEFT JOIN track_artist tar ON tar.track_id = t.id
                 LEFT JOIN artist ar ON ar.id = tar.artist_id",
            );
            let mut clauses: Vec<String> = Vec::new();
            let mut values: Vec<String> = Vec::new();
            if let Some(artist) = &filter.artist {
                clauses.push("EXISTS (SELECT 1 FROM track_artist x JOIN artist a ON a.id=x.artist_id WHERE x.track_id=t.id AND LOWER(a.name) LIKE ?)".to_string());
                values.push(format!("%{}%", artist.to_lowercase()));
            }
            if let Some(album) = &filter.album {
                clauses.push("LOWER(COALESCE(al.title, '')) LIKE ?".to_string());
                values.push(format!("%{}%", album.to_lowercase()));
            }
            if let Some(title) = &filter.title {
                clauses.push("LOWER(t.title) LIKE ?".to_string());
                values.push(format!("%{}%", title.to_lowercase()));
            }
            if let Some(missing) = &filter.missing {
                let code = match missing.as_str() {
                    "artist" => "missing_artist",
                    "title" => "missing_title",
                    "album" => "missing_album",
                    "duration" | "zero_duration" => "zero_duration",
                    other => return Err(DomainError::ConfigError(format!("unknown missing tag: {other}"))),
                };
                clauses.push("t.missing_tags LIKE ?".to_string());
                values.push(format!("%\"{code}\"%"));
            }
            if !clauses.is_empty() {
                sql.push_str(" WHERE ");
                sql.push_str(&clauses.join(" AND "));
            }
            sql.push_str(" ORDER BY t.title_norm ASC, t.id ASC");

            let mut stmt = conn.prepare(&sql).map_err(db_err)?;
            let params: Vec<&dyn rusqlite::ToSql> =
                values.iter().map(|v| v as &dyn rusqlite::ToSql).collect();
            let rows = stmt
                .query_map(params.as_slice(), |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, Option<String>>(2)?,
                        r.get::<_, Option<u16>>(3)?,
                        r.get::<_, u32>(4)?,
                        r.get::<_, String>(5)?,
                        r.get::<_, Option<String>>(6)?,
                        r.get::<_, i64>(7)?,
                        r.get::<_, Option<String>>(8)?,
                    ))
                })
                .map_err(db_err)?;

            let mut grouped: Vec<TrackSummary> = Vec::new();
            let mut index: HashMap<String, usize> = HashMap::new();
            let mut artists_by_track: HashMap<String, Vec<(i64, String)>> = HashMap::new();
            for row in rows {
                let (
                    id,
                    path,
                    title,
                    year,
                    duration_secs,
                    missing_json,
                    album,
                    position,
                    artist,
                ) = row.map_err(db_err)?;
                if let Some(artist) = artist {
                    artists_by_track
                        .entry(id.clone())
                        .or_default()
                        .push((position, artist));
                }
                if let Some(&idx) = index.get(&id) {
                    if album.is_some() && grouped[idx].album.is_none() {
                        grouped[idx].album = album;
                    }
                    continue;
                }
                let missing_tags: Vec<String> =
                    serde_json::from_str(&missing_json).unwrap_or_default();
                index.insert(id.clone(), grouped.len());
                grouped.push(TrackSummary {
                    id,
                    path,
                    title: title.unwrap_or_default(),
                    artists: Vec::new(),
                    album,
                    year,
                    duration_secs,
                    missing_tags,
                });
            }
            for track in &mut grouped {
                if let Some(mut entries) = artists_by_track.remove(&track.id) {
                    entries.sort_by_key(|(pos, _)| *pos);
                    entries.dedup();
                    track.artists = entries.into_iter().map(|(_, name)| name).collect();
                }
            }
            match filter.sort.as_str() {
                "artist" => grouped.sort_by(|a, b| {
                    a.artists
                        .first()
                        .map(String::as_str)
                        .unwrap_or("")
                        .cmp(b.artists.first().map(String::as_str).unwrap_or(""))
                        .then_with(|| a.title.cmp(&b.title))
                }),
                "album" => grouped.sort_by(|a, b| {
                    a.album
                        .as_deref()
                        .unwrap_or("")
                        .cmp(b.album.as_deref().unwrap_or(""))
                        .then_with(|| a.title.cmp(&b.title))
                }),
                "year" => grouped.sort_by_key(|t| t.year.unwrap_or(0)),
                // "title" y "added" ya usan el orden SQL por title_norm / id.
                _ => {}
            }
            let offset = filter.offset.unwrap_or(0);
            let take = filter.limit.unwrap_or(usize::MAX);
            Ok(grouped.into_iter().skip(offset).take(take).collect())
        })
    }

    fn get_track(&self, id_or_path: &str) -> Result<Option<TrackDetail>, DomainError> {
        self.with_conn(|conn| {
            let norm = normalize_alias(id_or_path);
            let by_path: Option<String> = conn
                .query_row(
                    "SELECT id FROM track WHERE path = ?1",
                    params![id_or_path],
                    |r| r.get(0),
                )
                .optional()
                .map_err(db_err)?;
            let by_alias: Option<String> = conn
                .query_row(
                    "SELECT canonical_id FROM local_music_alias WHERE alias_value = ?1",
                    params![norm],
                    |r| r.get(0),
                )
                .optional()
                .map_err(db_err)?;
            let id = by_path.or(by_alias).unwrap_or_else(|| id_or_path.to_string());

            let row: Option<TrackRow> = conn
                .query_row(
                    "SELECT id, path, title, year, duration_secs, track_number, disc_number,
                            size_bytes, date_modified, is_local, date_added, artwork_path, fingerprint
                     FROM track WHERE id = ?1",
                    params![id],
                    |r| {
                        Ok((
                            r.get(0)?,
                            r.get(1)?,
                            r.get(2)?,
                            r.get(3)?,
                            r.get(4)?,
                            r.get(5)?,
                            r.get(6)?,
                            r.get(7)?,
                            r.get(8)?,
                            r.get(9)?,
                            r.get(10)?,
                            r.get(11)?,
                            r.get(12)?,
                        ))
                    },
                )
                .optional()
                .map_err(db_err)?;
            let Some((
                id,
                path,
                title,
                year,
                duration_secs,
                track_number,
                disc_number,
                size_bytes,
                date_modified,
                is_local,
                date_added,
                artwork_path,
                fingerprint,
            )) = row
            else {
                return Ok(None);
            };

            let missing_json: String = conn
                .query_row(
                    "SELECT missing_tags FROM track WHERE id = ?1",
                    params![id],
                    |r| r.get(0),
                )
                .map_err(db_err)?;
            let missing_tags: Vec<String> = serde_json::from_str(&missing_json).unwrap_or_default();

            let mut ar_stmt = conn
                .prepare(
                    "SELECT ar.name FROM track_artist tar JOIN artist ar ON ar.id = tar.artist_id
                     WHERE tar.track_id = ?1 ORDER BY tar.position",
                )
                .map_err(db_err)?;
            let artists: Vec<String> = ar_stmt
                .query_map(params![id], |r| r.get(0))
                .map_err(db_err)?
                .collect::<Result<_, _>>()
                .map_err(db_err)?;

            let album_info: Option<(String, Option<String>)> = conn
                .query_row(
                    "SELECT al.title, al.artwork_url FROM track_album ta
                     JOIN album al ON al.id = ta.album_id WHERE ta.track_id = ?1",
                    params![id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()
                .map_err(db_err)?;

            let format: Option<FormatInfo> = conn
                .query_row(
                    "SELECT mime_type, codecs, bitrate, sample_rate, content_length, loudness_db
                     FROM format WHERE track_id = ?1",
                    params![id],
                    |r| {
                        Ok(FormatInfo {
                            mime_type: r.get(0)?,
                            codecs: r.get(1)?,
                            bitrate: r.get(2)?,
                            sample_rate: r.get(3)?,
                            content_length: r.get::<_, i64>(4)? as u64,
                            loudness_db: r.get(5)?,
                        })
                    },
                )
                .optional()
                .map_err(db_err)?;

            Ok(Some(TrackDetail {
                summary: TrackSummary {
                    id,
                    path,
                    title: title.unwrap_or_default(),
                    artists,
                    album: album_info.as_ref().map(|(t, _)| t.clone()),
                    year,
                    duration_secs,
                    missing_tags,
                },
                album_artist: None,
                track_number,
                disc_number,
                size_bytes: size_bytes as u64,
                date_modified,
                is_local: is_local == 1,
                date_added,
                artwork_path,
                fingerprint,
                format,
            }))
        })
    }

    fn resolve_alias(&self, path: &str) -> Result<Option<String>, DomainError> {
        self.with_conn(|conn| {
            conn.query_row(
                "SELECT canonical_id FROM local_music_alias WHERE alias_value = ?1",
                params![normalize_alias(path)],
                |r| r.get(0),
            )
            .optional()
            .map_err(db_err)
        })
    }

    fn resolve_existing(&self, track: &ScannedTrack) -> Result<Option<String>, DomainError> {
        self.with_conn(|conn| {
            let path_norm = normalize_alias(&track.path.to_string_lossy());
            let by_alias: Option<String> = conn
                .query_row(
                    "SELECT canonical_id FROM local_music_alias WHERE alias_value = ?1",
                    params![path_norm],
                    |r| r.get(0),
                )
                .optional()
                .map_err(db_err)?;
            if by_alias.is_some() {
                return Ok(by_alias);
            }
            conn.query_row(
                "SELECT id FROM track WHERE fingerprint = ?1
                 AND date_modified = ?2 AND size_bytes = ?3 LIMIT 1",
                params![
                    track.fingerprint,
                    track.date_modified,
                    track.size_bytes as i64
                ],
                |r| r.get(0),
            )
            .optional()
            .map_err(db_err)
        })
    }
}

fn upsert_format(conn: &Connection, id: &str, fmt: &FormatInfo) -> Result<(), DomainError> {
    conn.execute(
        "INSERT INTO format (track_id, mime_type, codecs, bitrate, sample_rate,
         content_length, loudness_db) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
         ON CONFLICT(track_id) DO UPDATE SET mime_type=excluded.mime_type,
         codecs=excluded.codecs, bitrate=excluded.bitrate, sample_rate=excluded.sample_rate,
         content_length=excluded.content_length, loudness_db=excluded.loudness_db",
        params![
            id,
            fmt.mime_type,
            fmt.codecs,
            fmt.bitrate,
            fmt.sample_rate,
            fmt.content_length as i64,
            fmt.loudness_db
        ],
    )
    .map_err(db_err)?;
    Ok(())
}

fn upsert_artists(conn: &Connection, id: &str, artists: &[String]) -> Result<(), DomainError> {
    conn.execute("DELETE FROM track_artist WHERE track_id = ?1", params![id])
        .map_err(db_err)?;
    for (position, name) in artists.iter().enumerate() {
        let norm = normalize_text(name).unwrap_or_else(|| name.to_lowercase());
        let artist_id = identity::artist_id(&norm);
        conn.execute(
            "INSERT OR IGNORE INTO artist (id, name, name_norm, is_local) VALUES (?1, ?2, ?3, 1)",
            params![artist_id, name, norm],
        )
        .map_err(db_err)?;
        conn.execute(
            "INSERT OR IGNORE INTO track_artist (track_id, artist_id, position)
             VALUES (?1, ?2, ?3)",
            params![id, artist_id, position as i64],
        )
        .map_err(db_err)?;
    }
    Ok(())
}

fn upsert_album(
    conn: &Connection,
    id: &str,
    album: Option<&str>,
    disc_number: Option<u16>,
    track_number: Option<u16>,
) -> Result<(), DomainError> {
    conn.execute("DELETE FROM track_album WHERE track_id = ?1", params![id])
        .map_err(db_err)?;
    let Some(title) = album else { return Ok(()) };
    let norm = normalize_text(title).unwrap_or_else(|| title.to_lowercase());
    let album_id = identity::album_id(&norm, "");
    conn.execute(
        "INSERT OR IGNORE INTO album (id, title, title_norm, is_local) VALUES (?1, ?2, ?3, 1)",
        params![album_id, title, norm],
    )
    .map_err(db_err)?;
    conn.execute(
        "INSERT INTO track_album (track_id, album_id, disc_number, track_number)
         VALUES (?1, ?2, ?3, ?4)",
        params![id, album_id, disc_number, track_number],
    )
    .map_err(db_err)?;
    Ok(())
}
