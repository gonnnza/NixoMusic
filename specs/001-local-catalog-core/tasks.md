---
description: "Task list for NixoMusic 001-local-catalog-core"
---

# Tasks: Catálogo Local + CLI + Esqueleto TUI

**Input**: Design documents from `/specs/001-local-catalog-core/`
**Prerequisites**: [plan.md](./plan.md), [spec.md](./spec.md), [research.md](./research.md), [data-model.md](./data-model.md), [contracts/](./contracts/), [quickstart.md](./quickstart.md), [constitution.md](../../.specify/memory/constitution.md)

**Tests**: requeridos por la Constitución (Principio III, Test-First no negociable). Cada fase de historia comienza con tests que deben FALLAR antes de implementar.

**Organization**: agrupado por historia de usuario (US1..US5) para entrega independiente.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: se puede ejecutar en paralelo (archivos distintos, sin dependencias incompletas)
- **[Story]**: US1..US5 en fases de historia; omitido en Setup, Foundational y Polish
- Rutas relativas a la raíz del repositorio según `plan.md`

---

## Phase 1: Setup (Shared Infrastructure)

**Purpose**: inicializar el workspace Rust y los controles de calidad.

- [x] T001 Crear el workspace `Cargo.toml` con `[workspace.package]` (`edition = "2024"`, `rust-version = "1.89"`, `license = "GPL-3.0"`), miembros `crates/core`, `crates/catalog`, `crates/io`, `crates/app`, `crates/cli`, y `rustfmt.toml` + `.clippy.toml` según `plan.md`
- [x] T002 [P] Añadir `Cargo.toml` de los 5 crates con dependencias y versiones exactas de `research.md` R-001..R-008 (`lofty 0.26.0`, `rusqlite 0.44.0` bundled, `uuid 1.30.1` v5, `clap 4.6.10`, `ratatui 0.30.2`, `crossterm 0.29.0`, `tokio 1.55.1`, `serde`, `serde_json`, `toml`, `dirs`, `walkdir`, `unicode-normalization`, `tracing`, `tracing-subscriber`, `thiserror`, `anyhow`; dev: `tempfile`, `proptest`)
- [x] T003 [P] Configurar workflow de CI `.github/workflows/ci.yml` con `cargo fmt --check`, `cargo clippy --all-targets -D warnings` y `cargo test --all-targets` (SC-004)
- [x] T004 [P] Crear `crates/cli/tests/common/fixtures.rs` con helper que genera audio sintético válido y escribe tags con `lofty` para MP3/FLAC/OGG/WAV (R-009), sin binarios committeados

---

## Phase 2: Foundational (Blocking Prerequisites)

**Purpose**: dominio puro, esquema SQLite y fronteras de adaptadores. **Bloquea todas las historias.**

- [x] T005 Crear `crates/core/src/lib.rs` con `#![forbid(unsafe_code)]`, `DomainError` (`thiserror`: `ReadError{path,source}`, `ParseError{path,source}`, `StorageError`, `ConfigError`, `DbVersionAhead`), y los DTOs `TrackMetadata`, `AudioProperties`, `MissingTag` según `contracts/domain-traits.md`
- [x] T006 [P] Crear `crates/core/src/normalize.rs`: NFKC + lowercase + colapso `[\s\p{Z}]+`, centinelas `<unknown>`/`<unknown artist>`/`<unknown album>`/`<unknown title>` → `None`, parseo `track/disc` `"3/12"` → `3` y año `1..9999` (FR-003, R-007)
- [x] T007 [P] Crear `crates/core/src/identity.rs`: `track_id` UUIDv5 sobre ruta canónica y `fingerprint` sobre `title_norm|artists_norm|album_norm` (R-007, `data-model.md` `track.id` y `track.fingerprint`)
- [x] T008 [P] Crear `crates/core/src/ports.rs` con los traits `MetadataProvider` y `AudioProvider` según `contracts/domain-traits.md` (FR-008, Principios I y VI)
- [x] T009 Crear `crates/catalog/migrations/0001_init.sql` con todas las tablas e índices de `data-model.md`: `track` (`track.id`, `track.path`, `track.title`, `track.title_norm`, `track.duration_secs`, `track.year`, `track.track_number`, `track.disc_number`, `track.size_bytes`, `track.date_modified`, `track.is_local`, `track.date_added`, `track.artwork_path`, `track.missing_tags`, `track.fingerprint`), `artist` (`artist.id`, `artist.name`, `artist.name_norm`, `artist.is_local`, `artist.artwork_url`), `album` (`album.id`, `album.title`, `album.title_norm`, `album.year`, `album.artwork_url`, `album.is_local`), `track_artist` (`track_artist.position`), `track_album` (`track_album.disc_number`, `track_album.track_number`), `album_artist` (`album_artist.position`), `format` (`format.track_id`, `format.mime_type`, `format.codecs`, `format.bitrate`, `format.sample_rate`, `format.content_length`, `format.loudness_db`), `playlist` (`playlist.id`, `playlist.name`, `playlist.description`, `playlist.created_at`, `playlist.updated_at`), `playlist_track` (`playlist_track.position`), `local_music_alias` (`local_music_alias.canonical_id`, `local_music_alias.alias_kind`, `local_music_alias.alias_value`, `local_music_alias.created_at`), con `ON DELETE CASCADE` e índices (FR-004)
- [x] T010 Crear `crates/catalog/src/db.rs` y `crates/catalog/src/migrations.rs`: `CatalogDb` con `rusqlite` bundled, `PRAGMA journal_mode=WAL`, `foreign_keys=ON`, `busy_timeout=60000`, `synchronous=NORMAL`, runner transaccional de migraciones embebidas (`schema_migrations` + `PRAGMA user_version`) con `DomainError::DbVersionAhead` sin borrado destructivo (R-003, R-004, FR-004, `data-model.md` `schema_migrations`)
- [x] T011 Crear `crates/catalog/src/repo.rs` con el trait `CatalogRepository` y la interface de transacciones atómicas usada por `app` (Principio IV, `data-model.md` «Transiciones de estado de track»)
- [x] T012 Crear `crates/io/src/local_metadata.rs`: `LocalFileMetadataProvider` implementa `MetadataProvider` con `lofty 0.26.0`, `ParseOptions::read_cover_art(false)` en escaneo, mapeo de `AudioFile` → `AudioProperties` y `missing_tags` (R-002, FR-002, FR-010, `contracts/domain-traits.md`)
- [x] T013 [P] Crear `crates/io/src/scanner.rs`: recorrido `walkdir` con `follow_links(false)`, dedupe por ruta canónica y cancelación cooperativa (R-008)
- [x] T014 [P] Crear `crates/io/src/config.rs`: struct `Config` (`toml` + `serde`) y resolución de rutas con `dirs` (`XDG_DATA_HOME`/`AppData`/`~/Library/Application Support`), flags `--config` y `--data-dir` con prioridad (FR-009, US5)
- [x] T015 Crear `crates/cli/src/args.rs` y `crates/cli/src/errors.rs`: `clap` con flags globales `--format human|json|jsonl`, `--config`, `--data-dir`, `-v/-q`, subcomandos `inspect|scan|list|info|audit|config`, y mapeo `DomainError` → JSON de error en `stderr` + códigos de salida `0..5` (`contracts/cli.md`, FR-006, Principio VII)
- [x] T016 Crear `crates/cli/src/main.rs` y `crates/cli/src/output.rs`: arranque `tokio`, init de `tracing`, y serializador determinista `human|json|jsonl` (FR-006, SC-003)

**Checkpoint**: foundation lista; las historias pueden implementarse en orden de prioridad.

---

## Phase 3: User Story 1 - Inspeccionar un archivo sin estado (Priority: P1) 🎯 MVP

**Goal**: `nixomusic inspect <PATH> --format json` devuelve tags y propiedades sin abrir ni crear BD.

**Independent Test**: `quickstart.md` escenarios 1 y 2; fixture con tags conocidos y fixture corrupto.

### Tests for User Story 1 (TDD: deben fallar primero)

- [x] T017 [P] [US1] Test de contrato en `crates/cli/tests/inspect.rs`: verifica el objeto JSON exacto de `contracts/cli.md`, `stdout` sin texto extra, `stderr` vacío y que NO se crea `catalog.db` (`--data-dir` temporal)
- [x] T018 [P] [US1] Test de error en `crates/cli/tests/inspect.rs`: archivo corrupto → `stdout` vacío, `code=READ_ERROR|PARSE_ERROR` en `stderr`, exit `3` (`contracts/cli.md`, US1.2)
- [x] T019 [P] [US1] Tests unitarios en `crates/core/src/normalize.rs` + `proptest` para NFKC, centinelas, `"3/12"` y año `1..9999` (FR-003, R-009)

### Implementation for User Story 1

- [x] T020 [US1] Implementar `crates/app/src/usecases/inspect.rs` invocando `MetadataProvider::read` sobre `TrackSource::LocalPath`, sin acceso a `catalog` (US1, FR-008, FR-010)
- [x] T021 [US1] Conectar el subcomando `inspect` en `crates/cli/src/main.rs` al caso de uso y al serializador de `contracts/cli.md` (FR-001, FR-006)

**Checkpoint**: US1 funcional y testeable de forma independiente; MVP del inspector listo.

---

## Phase 4: User Story 2 - Escanear biblioteca y consultar catálogo (Priority: P1)

**Goal**: `scan`, `list`, `info` sobre SQLite embebida, con escaneo idempotente e identidad estable ante renombrados.

**Independent Test**: `quickstart.md` escenarios 3..7 y 11.

### Tests for User Story 2 (TDD: deben fallar primero)

- [x] T022 [P] [US2] Test de contrato de esquema y migraciones en `crates/catalog/tests/migrations.rs` con `tempfile`: migración inicial idempotente, FKs activas y rechazo `DB_VERSION_AHEAD` sin borrado (US2.4, R-004, SC-004)
- [x] T023 [P] [US2] Test de integración en `crates/cli/tests/scan.rs`: `scan` sobre 3 fixtures + 1 no soportado, segundo `scan` con `unchanged=3, inserted=0, updated=0` (US2.1, SC-001, FR-005)
- [x] T024 [P] [US2] Test de integración en `crates/cli/tests/scan.rs`: renombrar un archivo preserva `track.id` vía `local_music_alias` y no duplica filas (US2.2, `data-model.md` `local_music_alias.canonical_id` y `local_music_alias.alias_value`)

### Implementation for User Story 2

- [x] T025 [US2] Implementar `crates/catalog/src/repo.rs`: upsert transaccional de `track` (`track.id`, `track.path`, `track.title`, `track.title_norm`, `track.duration_secs`, `track.year`, `track.track_number`, `track.disc_number`, `track.size_bytes`, `track.date_modified`, `track.is_local`, `track.date_added`, `track.artwork_path`, `track.missing_tags`, `track.fingerprint`), `format` (`format.mime_type`, `format.codecs`, `format.bitrate`, `format.sample_rate`, `format.content_length`, `format.loudness_db`), `artist` (`artist.name`, `artist.name_norm`, `artist.is_local`, `artist.artwork_url`), `album` (`album.title`, `album.title_norm`, `album.year`, `album.artwork_url`, `album.is_local`) y relaciones `track_artist`, `track_album`, `album_artist`, `playlist`, `playlist_track` según `data-model.md` (FR-004)
- [x] T026 [US2] Implementar resolución de alias y detección de cambios por `date_modified` + `size_bytes` en `crates/catalog/src/repo.rs` según `data-model.md` `track.date_modified`, `track.size_bytes`, `local_music_alias.alias_kind`, `local_music_alias.created_at` y «Transiciones de estado de track» (FR-005, US2.2)
- [x] T027 [US2] Implementar `crates/app/src/usecases/scan.rs`: recorre `scanner`, filtra por config, consulta `MetadataProvider`, aplica `identity.rs` y persiste en una transacción por lote con registro de `scan_error` por archivo (US2.1, US2.3, FR-002, FR-009)
- [x] T028 [US2] Implementar `crates/app/src/usecases/list.rs` e `info.rs`: consultas de `track`, `artist`, `album`, `format` con filtros y orden de `contracts/cli.md` (US2, FR-001)
- [x] T029 [US2] Conectar `scan`, `list`, `info` en `crates/cli/src/main.rs` con salida `contracts/cli.md` (FR-006, SC-002, SC-003)

**Checkpoint**: US1 y US2 independientemente funcionales; MVP completo de punta a punta.

---

## Phase 5: User Story 3 - Auditoría de calidad de metadata (Priority: P2)

**Goal**: `audit` detecta tags faltantes, duplicados (±3 s) y anomalías con códigos estables.

**Independent Test**: `quickstart.md` escenario 8.

### Tests for User Story 3 (TDD: deben fallar primero)

- [x] T030 [P] [US3] Test de integración en `crates/cli/tests/audit.rs`: `missing_artist`, `missing_title`, `missing_album`, `zero_duration`, `possible_duplicate` con duración ±3 s; verifica exit `0` y exit `1` con `--fail-on-issues` (US3.1, US3.2, `contracts/cli.md`)

### Implementation for User Story 3

- [x] T031 [US3] Implementar `crates/app/src/usecases/audit.rs` usando `track.missing_tags`, `track.fingerprint`, `track.duration_secs` y `track.path` según `data-model.md` y `contracts/cli.md` (US3, FR-003, R-007)
- [x] T032 [US3] Conectar `audit` en `crates/cli/src/main.rs` con el código de salida condicional (`contracts/cli.md`)

**Checkpoint**: US3 funcional sin romper US1/US2.

---

## Phase 6: User Story 4 - Esqueleto TUI de navegación del catálogo (Priority: P2)

**Goal**: TUI *Library* + *Details* consumiendo los mismos casos de uso que el CLI.

**Independent Test**: `quickstart.md` escenario 10; paridad de campos con `info <id> --format json`.

### Tests for User Story 4 (TDD: deben fallar primero)

- [x] T033 [P] [US4] Test de integración en `crates/cli/tests/tui_fallback.rs` y prueba del selector en `crates/cli/src/tui/mod.rs`: sin TTY o `NO_COLOR=1` imprime ayuda y sale `0` (US4.2, `contracts/tui.md`)
- [x] T034 [P] [US4] Test de paridad en `crates/cli/src/tui/state.rs`: el `Details` producido por `get_track_info` contiene exactamente los campos de `info <id> --format json` (US4.1, FR-007)

### Implementation for User Story 4

- [x] T035 [US4] Implementar `crates/cli/src/tui/state.rs` y `crates/cli/src/tui/mod.rs` sobre `ratatui 0.30.2`, `crossterm::event::EventStream` y Tokio, sin SQL ni `lofty` directos (FR-007, `contracts/tui.md`, R-006)
- [x] T036 [US4] Implementar `crates/cli/src/tui/views.rs` (vistas *Library* y *Details*, atajos `/`, `Enter`, `Esc`, `r`, `q`, tick 60 ms) y conexión del arranque en `crates/cli/src/main.rs` (US4, `contracts/tui.md`)
- [x] T037 [US4] Ejecutar escaneo en `tokio::task::spawn_blocking` y cerrar `CatalogDb` limpiamente al salir (`contracts/tui.md`, Principio IV), en `crates/cli/src/tui/mod.rs`

**Checkpoint**: US4 funcional; la TUI no duplica lógica del CLI.

---

## Phase 7: User Story 5 - Configuración de escaneo (Priority: P3)

**Goal**: `config.toml` con include/exclude, `min_duration_secs` y `data_dir`, más `config show|init`.

**Independent Test**: `quickstart.md` escenario 9 y US5.1/US5.2.

### Tests for User Story 5 (TDD: deben fallar primero)

- [x] T038 [P] [US5] Test de integración en `crates/cli/tests/config.rs`: el umbral `min_duration_secs` omite pistas cortas; `--data-dir` y `--config` tienen prioridad sobre defaults; `config init` no sobrescribe existente (US5.1, US5.2, FR-009)

### Implementation for User Story 5

- [x] T039 [US5] Completar `crates/io/src/config.rs` con merge de defaults + TOML + flags y conectarlo a `scan`, `config show` y `config init` en `crates/cli/src/main.rs` (FR-009, US5)

**Checkpoint**: las 5 historias son independientemente funcionales.

---

## Phase 8: Polish & Cross-Cutting Concerns

**Purpose**: validación final y calidad transversal.

- [ ] T040 [P] Añadir documentación de uso y ejemplos en `README.md` enlazando `contracts/cli.md` y `quickstart.md`
- [ ] T041 [P] Añadir benchmarks/tests de rendimiento para SC-001 (5.000 pistas < 10 s) y SC-005 (arranque TUI < 300 ms con 50.000 filas) en `crates/cli/tests/perf.rs`
- [ ] T042 Auditoría de seguridad: revisar ausencia de `unsafe` en `core`/`catalog`/`io`/`app`, que `inspect`/`scan` nunca escriban archivos de audio y que los logs no contengan rutas de credenciales (Principio V, FR-010)
- [ ] T043 Ejecutar `quickstart.md` completo (escenarios 1..11), `cargo fmt --check`, `cargo clippy --all-targets -D warnings`, `cargo test --all-targets` y verificar `Constitution Check` post-implementación (SC-003, SC-004)

---

## Dependencies & Execution Order

### Phase Dependencies

- **Setup (Phase 1)**: sin dependencias
- **Foundational (Phase 2)**: depende de Phase 1; **BLOQUEA** todas las historias
- **User Stories (Phase 3..7)**: dependen de Phase 2; ejecutables en orden P1 → P2 → P3 (o en paralelo con capacidad suficiente)
- **Polish (Phase 8)**: depende de las historias incluidas en el incremento

### User Story Dependencies

- **US1 (P1)**: tras Foundational; sin dependencias de otras historias (no abre BD)
- **US2 (P1)**: tras Foundational; usa `catalog` y `app`, independiente de US1
- **US3 (P2)**: tras Foundational; reutiliza datos de `catalog` de US2 (ejecutable tras US2)
- **US4 (P2)**: tras Foundational; consume los casos de uso de US2 vía `app`
- **US5 (P3)**: tras Foundational; afecta a `scan` (US2) y `config`

### Within Each User Story
Tests primero (FAIL) → implementación → verificación del checkpoint.

### Parallel Opportunities
- T002, T003, T004 en paralelo; T006, T007, T008, T013, T014 en paralelo dentro de Foundational
- T017, T018, T019 en paralelo; T022, T023, T024 en paralelo; T030 aislado; T033, T034 en paralelo; T038 aislado; T040, T041 en paralelo
- US1 y US2 pueden avanzar en paralelo tras Phase 2 si hay capacidad

---

## Parallel Example: User Story 1

```bash
# Tests (TDD, deben fallar antes de T020):
Task T017 "Contract test for inspect in crates/cli/tests/inspect.rs"
Task T018 "Error test for inspect in crates/cli/tests/inspect.rs"
Task T019 "Unit + proptest for normalization in crates/core/src/normalize.rs"
```

---

## Implementation Strategy

### MVP First (US1 + US2, ambos P1)
1. Phase 1 (Setup) → Phase 2 (Foundational)
2. Phase 3 (US1) → validar `inspect` de forma aislada
3. Phase 4 (US2) → validar `scan`/`list`/`info` e idempotencia
4. **STOP & VALIDATE** con `quickstart.md` escenarios 1..7 y 11

### Incremental Delivery
US1 → US2 → US3 → US4 → US5 → Polish; cada fase entrega valor sin romper la anterior.

---

## Notes

- `[P]` = archivos distintos y sin dependencias entre sí.
- `[Story]` traza cada tarea a `spec.md`.
- Cada tarea de implementación cita explícitamente `data-model.md` y los campos `Entity.field` restringidos que materializa.
- Commit después de cada tarea o grupo lógico; push incremental a `origin/main`.
