# Implementation Plan: Catálogo Local + CLI + Esqueleto TUI

**Branch**: `001-local-catalog-core` | **Date**: 2026-12-31 | **Spec**: [spec.md](./spec.md)

## Summary

NixoMusic `001` entrega el MVP vertical de la suite para PC: lectura de tags de
audio con `lofty` → normalización e identidad estable en `core` → catálogo
SQLite versionado con `rusqlite` + migraciones transaccionales → casos de uso en `app` → CLI
determinista (`--format human|json|jsonl`) y esqueleto TUI (`ratatui`) como
consumidores de esos mismos casos de uso. Sin red ni modificación de archivos;
los traits `MetadataProvider`/`AudioProvider` quedan definidos para `002+`,
tomando como referencia arquitectónica la separación dominio/BD/caché de
ArchiveTune sin portar código Android.

## Technical Context

**Language/Version**: Rust 1.101.0 (toolchain local), edition 2024, MSRV 1.89

**Primary Dependencies**:
- Metadata/audio: `lofty 0.26.0`
- Persistencia: `rusqlite 0.44.0` (`bundled`), runner de migraciones propio
- CLI/salida/config: `clap 4.6.10`, `serde 1.0.230`, `serde_json 1.0.158`, `toml 1.2.3`, `dirs 7.0.0`
- TUI/async: `ratatui 0.30.2`, `crossterm 0.29.0`, `tokio 1.55.1`
- Dominio/util: `unicode-normalization 0.1.26`, `walkdir 3.1.1`, `tracing 0.1.45`, `tracing-subscriber 0.3.24`, `thiserror 2.0.28`, `anyhow 1.0.105`
- Dev: `tempfile 3.27.0`, `proptest 1.12.0`

**Storage**: SQLite embebida `catalog.db` (WAL, `foreign_keys=ON`, migraciones
SQL embebidas con `schema_migrations`), configuración `config.toml`, arte opcional en
`data_dir/artwork/`. Sin red, sin caché de audio en `001`.

**Testing**: `cargo test --all-targets` (unitarias + proptest + contrato de
esquema + integración CLI por subproceso con fixtures generados), `cargo fmt
--check`, `cargo clippy --all-targets -D warnings`.

**Target Platform**: PC/desktop — Linux, macOS, Windows (exclusivamente).

**Project Type**: Cargo workspace (4 crates de biblioteca + 1 binario CLI/TUI).

**Performance Goals**: `scan` de 5.000 pistas < 10 s en SSD (SC-001); arranque
de TUI < 300 ms con 50.000 filas (SC-005); RSS < 100 MB.

**Constraints**: `#![forbid(unsafe_code)]` en `core`, `catalog`, `io`, `app`;
solo lectura de archivos de audio (FR-010); errores a `stderr`, salida
determinista; GPL-3.0 *clean-room*; sin APIs móviles ni evasión anti-bot.

**Scale/Scope**: hasta 50.000 pistas locales, un proceso, una BD; sin cuentas,
sin sincronización multiusuario, sin reproducción de audio.

## Constitution Check

*GATE: evaluado antes de Phase 0 y re-evaluado tras Phase 1.*

| Principio | Estado | Evidencia en el diseño |
|---|---|---|
| I. Library-First (Dominio Puro) | PASS | `core` sin IO; `MetadataProvider`/`AudioProvider` en `contracts/domain-traits.md`; `forbid(unsafe_code)`; adaptadores `io` y `catalog` dependen de `core` |
| II. Dual Interface CLI + TUI | PASS | `--format human\|json\|jsonl` en `contracts/cli.md`; `tui` consume `app`, sin SQL ni `lofty` (`contracts/tui.md`, FR-007) |
| III. Test-First | PASS | 3 capas de test en R-009; fixtures generados con `lofty`, `proptest`, tests de subproceso CLI |
| IV. Persistencia Versionada | PASS | runner transaccional con `schema_migrations` + `PRAGMA user_version`, WAL, `data-model.md`; sin fallback destructivo; índice de descargas separado reservado para `003` |
| V. Seguridad y Cumplimiento | PASS | sin `unsafe` en dominio; sin shell; allowlist de rutas; sin credenciales en `001`; sin marca ArchiveTune; plataforma PC |
| VI. Proveedores Intercambiables | PASS | traits definidos en `001`, `LocalFileMetadataProvider` única impl; fallo de archivo no corrompe la transacción |
| VII. Observabilidad | PASS | `tracing` + `-v/-q`, error estructurado `{code, message, path}` en `stderr` |
| VIII. Simplicidad (YAGNI) | PASS | TUI como módulo dentro de `cli` hasta `006`; sin `ffprobe`, sin ORM, sin caché de audio; 5 crates justificados por frontera de dominio |

**Gates**: sin violaciones. No requiere tabla de Complejidad.

## Project Structure

### Documentation (this feature)

```text
specs/001-local-catalog-core/
├── spec.md
├── plan.md              # este archivo
├── research.md          # Phase 0
├── data-model.md        # Phase 1
├── quickstart.md        # Phase 1
├── contracts/
│   ├── cli.md
│   ├── domain-traits.md
│   └── tui.md
└── tasks.md             # Phase 2 (/speckit.tasks, NO creado aquí)
```

### Source Code (repository root)

```text
Cargo.toml                       # workspace + [workspace.package] (edition 2024, GPL-3.0)
crates/
├── core/                        # entidades, DomainError, normalización, identidad, traits
│   └── src/{lib.rs, model.rs, normalize.rs, identity.rs, ports.rs}
├── catalog/                     # adaptador SQLite (rusqlite + migraciones propias)
│   ├── migrations/              # 0001_init.sql, ... + runner en src/migrations.rs
│   └── src/{lib.rs, db.rs, repo.rs}
├── io/                          # adaptador filesystem + lofty (MetadataProvider local)
│   └── src/{lib.rs, local_metadata.rs, scanner.rs, config.rs}
├── app/                         # casos de uso: inspect, scan, list, info, audit, config
│   └── src/{lib.rs, usecases/}
└── cli/                         # binario nixomusic (clap, formateo salida, módulo tui/)
    └── src/{main.rs, args.rs, output.rs, errors.rs, tui/}
tests/
├── integration/                 # CLI por subproceso sobre fixtures generados
└── fixtures/                    # helpers para generar audio sintético con lofty
.specify/                        # constitución, scripts, plantillas, workflows
specs/ROADMAP.md                 # hoja de ruta 001..006 y ADRs
```

**Structure Decision**: workspace de 5 crates separados por frontera arquitectónica
(dominio puro / persistencia / IO / casos de uso / presentación). La TUI vive
como módulo dentro de `cli` en `001` y se extraerá a `crates/tui` en `006`
cuando crezca; evitar prematuramente un sexto crate satisface el Principio VIII.
Sin carpeta `src/` en la raíz.

## Complexity Tracking

> Sin violaciones del Constitution Check; esta sección permanece vacía en `001`.

| Violation | Why Needed | Simpler Alternative Rejected Because |
|-----------|------------|-------------------------------------|
| N/A | — | — |

## Post-Design Constitution Check (re-evaluación Phase 1)

Sin cambios respecto al gate inicial: `data-model.md` mantiene la separación
catálogo/almacenamiento de audio, `contracts/cli.md` fija el contrato dual
CLI/TUI, `contracts/domain-traits.md` preserva la inversión de dependencias y
`quickstart.md` define validaciones medibles alineadas con SC-001..SC-005.
Ninguna decisión de Phase 0/1 introduce red, `unsafe` ni acoplamiento móvil.
