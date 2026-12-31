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
