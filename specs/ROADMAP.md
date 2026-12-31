# NixoMusic — Hoja de ruta de especificaciones

**Plataforma**: PC/desktop (Linux, macOS, Windows) — sin targets móviles.
**Licencia**: GPL-3.0 (implementación *clean-room*; referencia arquitectónica: ArchiveTune).
**Integración Spec Kit**: OpenCode (`.opencode/commands/speckit.*.md`).

| Spec | Título | Equivalente conceptual en ArchiveTune | Estado |
|------|--------|--------------------------------------|--------|
| `001-local-catalog-core` | Catálogo local + CLI + TUI | `LocalSongScanner`, `LocalAudioMetadataReader`, `song.db` | Escenarios y rendimiento validados en Linux |
| [`007-local-playback`](007-local-playback/spec.md) | Reproductor integrado, cola y controles | Reproductor y cola | Implementado; pendiente validar salida física y ejecución en macOS/Windows |
| [`002-provider-metadata`](002-provider-metadata/spec.md) | Metadatos online mediante MusicBrainz y YouTube Data API | `LocalMetadataRepository`, `MediaInfoRepository` | Búsqueda y sugerencias disponibles; sin escritura de metadatos remotos |
| [`003-offline-downloads`](003-offline-downloads/spec.md) | Cola offline y descargas reanudables desde fuentes autorizadas | `DownloadUtil`, `ExoDownloadService`, `FormatEntity` | Implementado; reanudación y tags probados con datos locales |
| [`004-external-downloader`](004-external-downloader/spec.md) | Adaptador a descargador externo de confianza | `openExternalDownloader` | Implementado |
| [`005-plugin-modules`](005-plugin-modules/spec.md) | Módulos de proveedor WASM aislados | Módulos `.arch` | Implementado, ABI propio |
| [`006-tui-complete`](006-tui-complete/spec.md) | TUI de biblioteca, reproducción, descargas y ajustes | UI Jetpack Compose | Implementada |

## Estado de implementación (2026-12-31)

- `001`: disponibles `inspect`, `scan`, `list`, `info`, `audit` y `config show|init`.
  La TUI tiene biblioteca y detalles; `inspect --artwork-out` exporta una
  portada sin modificar el audio original. En Linux, ambas metas de
  rendimiento se verificaron con datos sintéticos.
- `001` Phase 1 (Setup) y Phase 2 (Foundational) completadas y verificadas
  (`cargo test -p nixomusic-core -p nixomusic-catalog -p nixomusic-io`: 6/6 OK).
- Cambio de diseño registrado en `research.md` R-004: migraciones propias en
  lugar de `refinery` (conflicto de `links = "sqlite3"` con `rusqlite 0.44.0`).
- MSRV ajustada a 1.89 según requisitos reales de las dependencias.

## Ramas

`blood` es la rama principal para desarrollo, CI y nuevas entregas.
`main` y `migracion` se conservan como historial. Ver `docs/BRANCHES.md`.

## Decisiones de alcance (2026-12-31)

- **ADR-001 — Plataforma**: exclusivamente PC/desktop. ArchiveTune es móvil;
  se toman sus conceptos de dominio, no sus APIs Android (`MediaStore`, Media3).
- **ADR-002 — Proveedores online**: MusicBrainz y YouTube Data API, ambos de
  activación explícita. YouTube Data API aporta metadatos de videos, no una
  URL de audio ni acceso al catálogo completo de YouTube Music. El catálogo
  local debe seguir funcionando sin red. No se integra Innertube.
- **ADR-003 — Licencia y marca**: GPL-3.0; nombre `NixoMusic`; sin uso del
  nombre, logo ni código de ArchiveTune.
- **ADR-004 — Descomposición**: se conservan los identificadores `001`–`006`;
  `007` agrega reproducción local integrada y se entrega después de `001`,
  antes de los proveedores remotos. No necesita MPD.
- **ADR-005 — Descargas**: llevar a PC la experiencia de ArchiveTune: cola
  offline con pausa y reanudación, archivos gestionados por NixoMusic y
  opción de abrir una herramienta externa configurada. Solo fuentes que
  permiten descargar; no se eluden protecciones técnicas.
- **ADR-006 — Plugins**: módulos WASM aislados con capacidades explícitas;
  sin procesos nativos ni acceso ambiental a archivos, red o secretos.
