# Research: Catálogo Local + CLI + Esqueleto TUI

**Feature**: `001-local-catalog-core` | **Date**: 2026-12-31
**Fuentes**: toolchain local (`rustc 1.101.0`, `cargo 1.101.0`), crates.io API (versiones estables vigentes), arquitectura de referencia de ArchiveTune (`LocalAudioMetadataReader`, `LocalSongScanner`, `MusicDatabase`, `LocalMetadataRepository`).

## R-001: Lenguaje, edición y MSRV

- **Decision**: Rust 1.101.0 (estable instalada), `edition = "2024"`, MSRV declarada `1.89` (exigida por `lofty 0.26.0`, `rusqlite 0.44.0`, `ratatui 0.30.2`, `uuid 1.30.1`), sin dependencias C externas.
- **Rationale**: la toolchain local ya está disponible; edition 2024 habilita `gen` y mejoras de manejo de `unsafe`, coherente con `#![forbid(unsafe_code)]`.
- **Alternativas consideradas**: Rust 2021 (sin ventaja), Rust nightly (inaceptable para MVP estable).

## R-002: Lectura de tags y propiedades de audio

- **Decision**: `lofty 0.26.0` como única biblioteca de metadata en `001`.
  - `Tag::read_from_path` / `LoftyItem` para campos: `Title`, `Artist`, `AlbumArtist`, `Album`, `Track`, `Disc`, `Year`/`Date`, `Picture`.
  - `AudioFile::read_from` para duración, bitrate, sample_rate, canales y `FileType` → `mime_type`/`codecs`.
- **Rationale**: 100% Rust, sin dependencias C, cubre ID3v1/v2, MP4/iTunes, FLAC/Vorbis, OGG/Opus, APE y WAV en una sola API; además permite **escribir tags en `003`** sin cambiar dependencia.
- **Alternativas consideradas**:
  - `id3` + `metaflac` + `mp4ameta`: fragmentación en 3+ crates y manejo manual de formatos.
  - `ffprobe` por subproceso: dependencia externa no garantizada en equipos de usuario y ~10x más lento por archivo (un fork por pista). Se descarta para `001`; `ffprobe` solo como diagnóstico opcional futuro.
- **Nota de rendimiento**: `lofty::read_from_path` con `ParseOptions::new().read_cover_art(false)` en `scan`, y `read_cover_art(true)` solo en `inspect`/`info` cuando se solicite arte; evita decodificar carátulas de MB en escaneos masivos (SC-001).

## R-003: Persistencia SQLite

- **Decision**: `rusqlite 0.44.0` con feature `bundled` (libsqlite3-sys compilada), una `Connection` serializada por `Mutex` dentro del adaptador `catalog`, `PRAGMA journal_mode=WAL`, `foreign_keys=ON`, `busy_timeout=60000`, `synchronous=NORMAL`.
- **Rationale**: síncrono, sin acoplamiento al runtime `tokio`, transacciones explícitas y dependencias mínimas; ideal para una app de escritorio de un solo proceso. `bundled` elimina la variabilidad de SQLite del sistema en Linux/macOS/Windows.
- **Alternativas consideradas**:
  - `sqlx 0.9.1`: async y macros compile-time checked, pero aumenta tiempo de compilación y complejidad sin beneficio para consultas locales síncronas.
  - `redb`/`sled`: sin SQL ad-hoc para búsquedas por artista/álbum/auditoría.
  - SQLite del sistema (`!bundled`): versiones dispares entre plataformas.

## R-004: Migraciones de esquema (revisado durante Phase 1)

- **Decisión final**: runner propio y transaccional en `crates/catalog/src/migrations.rs`
  (~60 LOC), con SQL numerado embebido (`include_str!` desde
  `crates/catalog/migrations/`), tabla `schema_migrations(version INTEGER PRIMARY KEY,
  name TEXT, applied_at TEXT)` y `PRAGMA user_version` sincronizado.
- **Motivo del cambio**: `refinery 0.10.0` restringe `rusqlite` a `>=0.23, <=0.40`,
  lo que provoca un conflicto `links = "sqlite3"` con `rusqlite 0.44.0` (R-003).
  El runner propio elimina esa dependencia, mantiene FR-004 y permite control
  exacto del error `DB_VERSION_AHEAD` (Principio VIII).
- **Rationale**: migraciones idempotentes y transaccionales embebidas en el
  binario, con detección explícita de versión futura; cumple FR-004 y el caso
  borde «BD de versión superior».
- **Alternativas consideradas**: fijar `rusqlite 0.40` para conservar `refinery`
  (depende de una versión antigua y añade `config`/`toml` propios), `diesel`
  (ORM pesado para este dominio).
- **Regla de seguridad**: si la BD declara una versión mayor que la máxima
  conocida por el binario → `DomainError::DbVersionAhead` (exit 4) y **nunca**
  borrado destructivo (a diferencia de `fallbackToDestructiveMigration` de ArchiveTune).

## R-005: CLI y contrato de salida

- **Decision**: `clap 4.6.10` (derive) con subcomandos `inspect`, `scan`, `list`, `info`, `audit`, `config`; flags globales `--format human|json|jsonl`, `--config <path>`, `--data-dir <path>`, `-v/--verbose`, `-q/--quiet`. `serde 1.0.230` + `serde_json 1.0.158` para la salida estructurada. `thiserror 2.0.28` en dominio; `anyhow 1.0.105` solo en el binario.
- **Rationale**: `--format json` es el contrato estable que consume tanto scripts como la TUI y los tests de contrato (principio II).
- **Alternativas consideradas**: `argh` (menos ergonomía para subcomandos anidados), `bpaf` (menor adopción).

## R-006: TUI

- **Decision**: `ratatui 0.30.2` + `crossterm 0.29.0` + `tokio 1.55.1` (`EventStream`), renderizado bajo demanda + tick de 60 ms. Detección de TTY con `std::io::IsTerminal` y `NO_COLOR=1`: sin TTY imprime ayuda y sale 0 (US4.2).
- **Rationale**: la TUI llama únicamente a los casos de uso del core (Principio II); el event loop async permite integrar `002..006` sin reescribir la capa UI.
- **Alternativas consideradas**: `cursive` (menos control de layout), ANSI manual (frágil y sin manejo de eventos).

## R-007: Normalización e identidad de pistas

- **Decision**: normalización `unicode-normalization 0.1.26`: NFKC → lowercase → colapso de espacios (`[\s\p{Z}]+` → `" "`), con valores centinela ignorados (`<unknown>`, `unknown artist`, `unknown album`, `unknown title`), inspirada en `LocalAudioMetadataReader` y `LocalMetadataRepository` de ArchiveTune.
  - `track.id`: hash estable (UUIDv5-compatible sobre bytes SHA-1) de la ruta canónica normalizada, con tabla `local_music_alias` para preservar la identidad ante renombrados (equivalente a `LocalMusicIdentity`).
  - `track.fingerprint`: hash de `(title_norm, artists_norm, album_norm)` para detección de duplicados con tolerancia de duración ±3 s (regla de `LocalMetadataRepository`, SC/usuario de `002`).
  - `track/disc` `"3/12"` → `3`; año = primer grupo de 4 dígitos en `1..9999`.
- **Rationale**: permite coincidencias exactas deterministas y exportación auditables sin depender de IDs de proveedores online.
- **Alternativas consideradas**: comparación literal de tags (falla con mayúsculas/espacios/NFC vs NFD), IDs efímeros por índice de escaneo (rompen al renombrar).

## R-008: Recorrido de directorios y configuración

- **Decision**: `walkdir 3.1.1` con `follow_links(false)` y deduplicación por ruta canónica; exclusiones por prefijo de ruta normalizada desde `config.toml` (`toml 1.2.3`, `dirs 7.0.0` para `XDG_DATA_HOME` / `AppData` / `~/Library/Application Support`).
- **Rationale**: predictable, sin respetar `.gitignore` accidentalmente (un repo con música no debe ocultar pistas), seguro frente a symlinks circulares y Ctrl-C cooperativo comprobando `current_coroutine_context().ensureActive()` / flag atómico.
- **Alternativas consideradas**: `ignore 0.4.35` (trae semántica gitignore no deseada).

## R-009: Estrategia de pruebas

- **Decision**: `cargo test` con tres capas:
  1. Unitarias en `core` (normalización, parseo de tags/duración, reglas de identidad) + `proptest 1.12.0` para propiedades NFKC/idempotencia.
  2. Contrato de esquema y migraciones en `catalog` con `tempfile 3.27.0` (incluye migración de versión futura y transacciones).
  3. Integración CLI con `std::process::Command` y `CARGO_BIN_EXE_nixomusic` sobre fixtures de audio generados en tiempo de test con `lofty` (tag writing) + bytes mínimos válidos por formato.
- **Rationale**: los fixtures autogenerados evitan binarios opacos en el repo y permiten probar `001` completamente offline (Principio III).
- **Alternativas consideradas**: fixtures binarios committeados (difíciles de auditar), depender de `ffprobe` en CI.

## Resumen de decisiones (NEEDS CLARIFICATION resueltas)

| Incógnita del Technical Context | Resolución |
|---|---|
| Versión de Rust / edición | 1.101.0, edition 2024, MSRV 1.85 |
| Librería de tags | `lofty 0.26.0` (sin ffprobe) |
| Motor de BD | `rusqlite 0.44.0` bundled + WAL |
| Migraciones | runner transaccional propio (`schema_migrations` + `PRAGMA user_version`), sin fallback destructivo |
| Framework CLI / TUI | `clap 4.6.10` / `ratatui 0.30.2` + `crossterm 0.29.0` |
| Normalización / walker / config | `unicode-normalization`, `walkdir`, `toml` + `dirs` |
