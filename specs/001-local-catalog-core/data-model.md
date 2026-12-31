# Data Model: Catálogo Local (001)

**Feature**: `001-local-catalog-core` | **Storage**: SQLite embebida (`catalog.db`, WAL, migraciones SQL transaccionales con `schema_migrations`).
Inspirada en el dominio de `song.db` de ArchiveTune, recortada al alcance local de `001` y sin dependencias Android.

## Entidades

### `track`
| Campo | Tipo | Regla |
|---|---|---|
| `id` | TEXT PK | UUIDv5 sobre ruta canónica y discriminador; estable ante re-escaneos |
| `path` | TEXT UNIQUE NOT NULL | Ruta absoluta canónica del archivo en disco |
| `title` | TEXT NULL | Tag original; `NULL` si ausente o centinela desconocido |
| `title_norm` | TEXT NOT NULL | NFKC + lowercase + colapso de espacios |
| `duration_secs` | INTEGER NOT NULL | ≥ 0, derivado de `lofty::AudioFile` |
| `year` | INTEGER NULL | `1..9999` |
| `track_number` | INTEGER NULL | > 0, `"3/12"` → `3` |
| `disc_number` | INTEGER NULL | > 0, `"1/2"` → `1` |
| `size_bytes` | INTEGER NOT NULL | > 0 |
| `date_modified` | INTEGER NOT NULL | Segundos Unix (`mtime`) |
| `is_local` | INTEGER NOT NULL DEFAULT 1 | Siempre `1` en `001` |
| `date_added` | TEXT NOT NULL | RFC 3339 UTC |
| `artwork_path` | TEXT NULL | Reservado para un caché gestionado. `inspect --artwork-out` exporta bajo demanda sin escribir el catálogo. |
| `missing_tags` | TEXT NOT NULL | Array JSON de códigos (`missing_title`, `missing_artist`, `missing_album`, `zero_duration`) |
| `fingerprint` | TEXT NOT NULL | Hash de `title_norm|artists_norm|album_norm`; base de `possible_duplicate` (±3 s) |

### `artist`
| Campo | Tipo | Regla |
|---|---|---|
| `id` | TEXT PK | UUIDv5 sobre `name_norm` en `001` |
| `name` | TEXT NOT NULL | Primer valor no-centinela |
| `name_norm` | TEXT NOT NULL UNIQUE | Normalización canónica (FR-003) |
| `is_local` | INTEGER DEFAULT 1 | Reservado para `002` |
| `artwork_url` | TEXT NULL | Reservado |

### `album`
| Campo | Tipo | Regla |
|---|---|---|
| `id` | TEXT PK | UUIDv5 sobre `title_norm|album_artists_norm` |
| `title` | TEXT NOT NULL | Tag original |
| `title_norm` | TEXT NOT NULL | Normalizado |
| `year` | INTEGER NULL | `1..9999` |
| `artwork_url` | TEXT NULL | Reservado |
| `is_local` | INTEGER DEFAULT 1 | Reservado |

### `track_artist`, `track_album`, `album_artist`
Tablas de relación N:M con `position INTEGER` para artistas (orden de créditos) y `disc_number`/`track_number` en `track_album`. Claves foráneas con `ON DELETE CASCADE`.

### `format`
`track_id TEXT PK REFERENCES track(id) ON DELETE CASCADE`, `mime_type`, `codecs`, `bitrate INTEGER`, `sample_rate INTEGER`, `content_length INTEGER`, `loudness_db REAL NULL`. Derivado de `lofty::AudioFile` + `FileProperties`.

### `playlist`, `playlist_track`
Estructura mínima reservada por FR-004: `playlist(id, name, description, created_at, updated_at)` y `playlist_track(playlist_id, track_id, position)` con cascade.

### `local_music_alias`
`canonical_id TEXT`, `alias_kind TEXT` (`path`), `alias_value TEXT UNIQUE`, `created_at TEXT`. Permite conservar `track.id` cuando un archivo se renombra: si aparece un `path` previamente aliasado, se reutiliza el `canonical_id` y se actualiza `track.path`.

### `schema_migrations`
`version INTEGER PRIMARY KEY`, `name TEXT NOT NULL`, `applied_at TEXT NOT NULL`.
Gestionada por el runner de `crates/catalog/src/migrations.rs` junto con
`PRAGMA user_version`. Si la BD declara una versión mayor que la máxima conocida
por el binario → `DomainError::DbVersionAhead` (exit 4), sin borrado (R-004).

## Índices
- `idx_track_path` (UNIQUE, implícito), `idx_track_title_norm`, `idx_track_fingerprint`, `idx_track_date_modified`
- `idx_artist_name_norm` (UNIQUE), `idx_album_title_norm`
- `idx_track_artist_artist`, `idx_track_album_album`, `idx_album_artist_artist`

## Reglas de validación (FR-002, FR-003)
1. Valores en `{<unknown>, unknown artist, unknown album, unknown title}` (case-insensitive) ⇒ `NULL`.
2. NFKC → lowercase (`Locale:: unfolding` en Rust: `to_lowercase()`) → colapso `[\s\p{Z}]+` → `" "`.
3. `track_number`/`disc_number`: parte entera antes de `/`, solo si > 0.
4. `year`: primer grupo `\d{4}` en `1..9999` (de `Year` o `Date`).
5. `date_modified` + `size_bytes` sin cambios ⇒ fila sin tocar (idempotencia, SC-001).
6. Toda actualización de catálogo ocurre dentro de una única transacción; si falla un archivo, se registra `scan_error` y continúa el resto, sin dejar filas parciales.

## Transiciones de estado de `track`
```text
[ausente] --scan(path nuevo)--> Indexed
Indexed   --scan(mtime/size igual)--> Indexed (sin escritura)
Indexed   --scan(mtime/size distinto)--> Stale --> relectura de tags --> Updated (misma id)
Indexed   --scan(path confirmado ausente dentro de las raíces escaneadas)--> Removed
Indexed   --scan(renombrado, coincidencia única con ruta anterior ausente)--> Updated
  (resolución por `track.fingerprint` + `track.date_modified` + `track.size_bytes`;
   la ruta anterior queda registrada como alias de consulta)
```

Las pistas fuera del alcance de un escaneo parcial, excluidas o que siguen
presentes pero no pueden leerse no se eliminan del catálogo.
