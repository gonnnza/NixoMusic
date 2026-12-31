# Contract: CLI `nixomusic` (001)

## Sintaxis global

```text
nixomusic [GLOBAL_OPTS] <SUBCOMMAND> [ARGS]
nixomusic                       # abre la TUI (ver contracts/tui.md)
```

**Global opts** (antes del subcomando):
| Flag | Valor | Default |
|---|---|---|
| `--format` | `human\|json\|jsonl` | `human` |
| `--config` | `<path>` | `<config_dir>/nixomusic/config.toml` |
| `--data-dir` | `<path>` | `<data_dir>/nixomusic` |
| `-v, --verbose` / `-q, --quiet` | nivel de `tracing` | `info` |
| `-h, --help` / `-V, --version` | — | — |

## Subcomandos

### `inspect <PATH>`
`--artwork-out <PATH>` extrae la portada embebida a un archivo nuevo. `artwork`
contiene `mime_type`, `size_bytes` y `path` si se extrajo, o `null` si no se
solicitó o no hay portada. No sobrescribe el archivo de destino.

Lee tags y propiedades **sin abrir ni crear BD** (US1).
```json
{
  "path": "/music/a.flac",
  "format": { "mime_type": "audio/flac", "codecs": "FLAC", "bitrate": 0, "sample_rate": 44100, "content_length": 12345 },
  "title": "Song", "artist": "A", "album_artist": null, "album": "B",
  "track_number": 3, "disc_number": 1, "year": 2024, "duration_secs": 215,
  "size_bytes": 12345, "missing_tags": [], "artwork": null
}
```

### `scan [PATH ...]`
Escanea rutas o las `included_paths` del config; opciones `--exclude <PATH>` (repetible), `--min-duration-secs <N>`, `--dry-run`.
```json
{ "scanned": 5000, "inserted": 12, "updated": 3, "unchanged": 4985, "removed": 1, "errors": [{ "path": "...", "code": "READ_ERROR", "message": "..." }] }
```

### `list`
Filtros: `--artist`, `--album`, `--title`, `--missing <tag>`, `--limit <N>`, `--offset <N>`, `--sort title|artist|album|year|added`.
Salida: array JSON (o una línea JSONL por pista) con `{id, path, title, artists[], album, year, duration_secs, missing_tags}`.

### `info <ID_OR_PATH>`
Devuelve la entidad `track` completa + `artist[]`, `album`, `format` (equivalente al panel *Details* que consumirá la TUI).

### `audit [PATH]`
Opciones: `--fail-on-issues`, `--format`.
```json
{ "checked": 120, "issues": [{ "code": "missing_artist|missing_title|missing_album|zero_duration|possible_duplicate", "path": "...", "message": "..." }] }
```

### `config show|init`
`show` imprime la configuración efectiva (origen + valores); `init` escribe `config.toml` de ejemplo **sin sobrescribir** uno existente.

## Contrato de errores (stderr, sin PII de credenciales)

```json
{ "error": { "code": "READ_ERROR|PARSE_ERROR|DB_VERSION_AHEAD|DB_LOCKED|CONFIG_INVALID|USAGE", "message": "...", "path": "/music/a.mp3" } }
```
En `--format human` se imprime el mismo mensaje en texto plano.

## Códigos de salida

| Code | Significado |
|---|---|
| `0` | Éxito (o `audit` informativo sin `--fail-on-issues`) |
| `1` | `audit --fail-on-issues` encontró incidencias |
| `2` | Error de uso / argumentos / configuración inválida (clap) |
| `3` | Error de E/S o parseo de audio (`READ_ERROR`, `PARSE_ERROR`) |
| `4` | Error de BD o migración (`DB_VERSION_AHEAD`, `DB_LOCKED`) |
| `5` | Reservado para errores de proveedor (`002+`); no usado en `001` |

## Estabilidad
Los nombres de campos JSON y los códigos de error/incidencia son contrato público: cualquier cambio requiere bump de versión de spec y actualización de `contracts/cli.md`.
