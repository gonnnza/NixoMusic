# NixoMusic — Hoja de ruta de especificaciones

**Plataforma**: PC/desktop (Linux, macOS, Windows) — sin targets móviles.
**Licencia**: GPL-3.0 (implementación *clean-room*; referencia arquitectónica: ArchiveTune).
**Integración Spec Kit**: OpenCode (`.opencode/commands/speckit.*.md`).

| Spec | Título | Equivalente conceptual en ArchiveTune | Estado |
|------|--------|--------------------------------------|--------|
| `001-local-catalog-core` | Catálogo local + CLI + esqueleto TUI | `LocalSongScanner`, `LocalAudioMetadataReader`, `song.db` | Draft |
| `002-provider-metadata` | Traits de proveedores + metadata online (Innertube opt-in) | `InnerTube`, `LocalMetadataRepository`, `MediaInfoRepository` | Planificada |
| `003-offline-downloads` | Descargas resumables con tags reales e índice SQLite | `DownloadUtil`, `ExoDownloadService`, `FormatEntity` | Planificada |
| `004-external-downloader` | Adaptador seguro a descargador externo (`yt-dlp`, etc.) | `openExternalDownloader` | Planificada |
| `005-plugin-modules` | Módulos de proveedor (JSON-RPC subproceso / WASM) | Módulos `.arch` | Planificada |
| `006-tui-complete` | TUI completa (biblioteca, detalles, descargas, ajustes) | UI Jetpack Compose | Planificada |

## Estado de implementación (2026-12-31)

- `001`: disponibles `inspect`, `scan`, `list`, `info`, `audit` y `config show|init`.
  Disponible también la TUI de biblioteca y detalles. Pendiente: validación
  final, incluidos los objetivos de rendimiento.
- `001` Phase 1 (Setup) y Phase 2 (Foundational) completadas y verificadas
  (`cargo test -p nixomusic-core -p nixomusic-catalog -p nixomusic-io`: 6/6 OK).
- Cambio de diseño registrado en `research.md` R-004: migraciones propias en
  lugar de `refinery` (conflicto de `links = "sqlite3"` con `rusqlite 0.44.0`).
- MSRV ajustada a 1.89 según requisitos reales de las dependencias.

## Ramas

`main` (baseline + avances) · `migracion` (rama de trabajo de migración) ·
`blood` (integrada vía merge en `migracion` y `main`). Ver `docs/BRANCHES.md`.

## Decisiones de alcance (2026-12-31)

- **ADR-001 — Plataforma**: exclusivamente PC/desktop. ArchiveTune es móvil;
  se toman sus conceptos de dominio, no sus APIs Android (`MediaStore`, Media3).
- **ADR-002 — Puerta de cumplimiento del proveedor Innertube**: opt-in, con
  sesión del usuario, **sin evasión de protecciones técnicas**; degradación
  limpia a modo local ante fallos de token/bot-detection. *Asumida ratificada;
  confirmar antes de redactar `002`.*
- **ADR-003 — Licencia y marca**: GPL-3.0; nombre `NixoMusic`; sin uso del
  nombre, logo ni código de ArchiveTune.
- **ADR-004 — Descomposición**: 6 specs secuenciales, MVP vertical en `001`.
