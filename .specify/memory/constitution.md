# NixoMusic Constitution

## Core Principles

### I. Library-First (Dominio Puro)
Toda capacidad vive primero en crates `core`/`domain` sin IO de red ni de sistema
de archivos. Los adaptadores (SQLite, filesystem, HTTP, TUI, plugins) dependen
de traits definidos en el dominio, nunca al revés. `#![forbid(unsafe_code)]`
en dominio y catálogo.

### II. Dual Interface: CLI Determinista + TUI Consumidora
Toda operación expuesta en la TUI existe también como subcomando no interactivo:
`stdin/args → stdout`, errores → `stderr`, códigos de salida estables,
`--format human|json|jsonl`. La TUI (ratatui) es una *vista* sobre el mismo
core y los mismos casos de uso, no una bifurcación de lógica.

### III. Test-First (NON-NEGOTIABLE)
TDD: test → revisión → fallo esperado → implementación. Tests unitarios con
fixtures de audio generados, tests de contrato de esquema SQLite y tests de
integración con `tempdir`; propiedades de normalización con `proptest`.

### IV. Persistencia Versionada y Transaccional
SQLite embebida (equivalente conceptual a `song.db` de ArchiveTune) con
migraciones numeradas e idempotentes, WAL, escrituras atómicas y una frontera
de datos explícita (`data-model.md`). El índice de descargas y la caché de audio
son almacenamiento separado del catálogo, nunca mezclados en la misma tabla.

### V. Seguridad y Cumplimiento
Sin `unsafe` en dominio; sin `shell=true` ni interpolación de comandos en el
adaptador externo; allowlist de rutas/carpetas; secretos (cookies/tokens) en
store con permisos 0600 y jamás en logs; proveedores remotos opt-in, sin evasión
de protecciones técnicas ni suplantación de marca (ArchiveTune no está afiliado
a Google/YouTube y su nombre/logo no se reutilizan).

### VI. Proveedores Intercambiables y Degradación Limpia
`MetadataProvider` y `AudioProvider` como traits. El modo local siempre
funciona sin red. Un proveedor remoto o plugin fallido nunca corrompe el
catálogo: se registra el error y se conservan los tags del archivo.

### VII. Observabilidad
`tracing` estructurado con niveles por subsistema, `--verbose/--quiet`,
`--format json` para máquinas, mensajes de error accionables (qué archivo,
qué tag, qué migración). Sin PII ni credenciales en trazas.

### VIII. Simplicidad (YAGNI)
Cada feature se entrega como slice vertical independiente y demostrable.
No se añaden abstracciones, cachés ni concurrencia sin un caso de uso medido.

## Constraints Adicionales

- **Plataforma**: exclusivamente PC/desktop (Linux, macOS, Windows). Sin
  objetivos Android/iOS, sin dependencias de `MediaStore` ni `Media3`.
- **Stack**: Rust (edition 2024), `tokio`, `clap`, `ratatui` + `crossterm`,
  `lofty` (ID3/MP4/FLAC/Vorbis/Opus), `rusqlite` (bundled) o `sqlx`,
  `reqwest` + `rustls`, `serde`, `tracing`, `thiserror`.
- **Rendimiento objetivo**: escaneo de 5.000 pistas < 10 s en SSD; arranque
  de TUI < 300 ms; memoria residente < 100 MB con 50.000 pistas en catálogo.
- **Licencia**: GPL-3.0. Implementación *clean-room* inspirada en la
  arquitectura de ArchiveTune, sin copia de código ni uso de su marca.
- **Referencia arquitectónica (ArchiveTune)**: separación catálogo/caché,
  lectura de tags + enriquecimiento opcional con validación estricta
  (título/artista/álbum normalizados y duración ±3 s), proveedores
  intercambiables y descargador externo delegado.

## Development Workflow
`cargo fmt --check` + `cargo clippy -D warnings` + `cargo test` en cada PR;
`/speckit-analyze` antes de `/speckit-implement`; `/speckit-converge` al cerrar
cada spec.

## Governance
La Constitution prevalece sobre cualquier plan. Enmiendas requieren ADR +
actualización de specs y re-chequeo del `Constitution Check` en `plan.md`.

**Version**: 1.0.0 | **Ratified**: 2026-12-31 | **Last Amended**: 2026-12-31
