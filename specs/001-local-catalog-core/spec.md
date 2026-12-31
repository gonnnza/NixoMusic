# Feature Specification: Catálogo Local + CLI + Esqueleto TUI

**Feature Branch**: `001-local-catalog-core`
**Created**: 2026-12-31 | **Status**: Draft
**Input**: "MVP vertical de NixoMusic: escaneo y consulta de metadata local con SQLite, CLI determinista y esqueleto TUI, exclusivamente para PC"

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Inspeccionar un archivo sin estado (Priority: P1)
Como usuario en PC, quiero pasar la ruta de un archivo de audio y ver sus tags
y propiedades técnicas sin modificar nada ni crear base de datos.
**Why this priority**: es el núcleo de confianza del inspector y se prueba sin
fixtures de BD; habilita el contrato `--format json` desde el día 1.
**Independent Test**: `nixomusic inspect cancion.flac --format json` sobre un
fixture con tags conocidos devuelve título/artista/álbum/año/duración exactos y
no crea ningún archivo en el directorio de datos.
**Acceptance Scenarios**:
1. **Given** un MP3 con ID3v2.4 válido, **When** `inspect <path> --format json`,
   **Then** sale JSON con `title`, `artist`, `album`, `duration_secs`, `format` y exit 0.
2. **Given** un archivo corrupto o no soportado, **When** `inspect`, **Then** el
   error va a `stderr` con la ruta y la causa, `stdout` queda vacío y exit != 0.
3. **Given** tags ausentes o valores `<unknown>`, **When** `inspect`, **Then** los
   campos son `null` (no cadenas basura) y el informe incluye `missing_tags`.

---

### User Story 2 - Escanear biblioteca y consultar catálogo (Priority: P1)
Como usuario, quiero escanear una carpeta y luego listar/buscar canciones,
artistas y álbumes desde la SQLite embebida.
**Why this priority**: entrega el MVP completo de punta a punta
(tags → SQLite → consulta) sobre el que se construyen las demás specs.
**Independent Test**: `scan <dir>` seguido de `list --artist "X" --format jsonl`
sobre 3 fixtures devuelve exactamente las pistas esperadas; un segundo `scan`
sin cambios no modifica ninguna fila.
**Acceptance Scenarios**:
1. **Given** un directorio con 3 audios soportados y 1 archivo no soportado,
   **When** `scan`, **Then** se insertan 3 `tracks` y se ignoran los demás; el
   re-scan sin cambios es idempotente (`date_modified` + `size_bytes`).
2. **Given** un track renombrado en disco, **When** `scan`, **Then** se actualiza
   su ruta sin duplicar la entidad, aplicando identidad estable.
3. **Given** una carpeta excluida en la configuración, **When** `scan`, **Then**
   ningún archivo de esa ruta entra al catálogo.
4. **Given** la BD en una versión de esquema superior a la del binario, **When**
   arranca cualquier comando, **Then** falla con mensaje accionable sin borrar datos.

---

### User Story 3 - Auditoría de calidad de metadata (Priority: P2)
Como usuario, quiero detectar tags faltantes, duplicados y anomalías (duración 0,
artista desconocido) y exportar el informe para limpiar mi biblioteca.
**Why this priority**: convierte el catálogo en una herramienta de mantenimiento
y define códigos de incidencia reutilizables en `002`.
**Independent Test**: `audit <dir> --format json` sobre fixtures con defectos
conocidos enumera cada incidencia con ruta y código estable.
**Acceptance Scenarios**:
1. **Given** dos archivos con mismo título+artista+álbum y duración ±3 s,
   **When** `audit`, **Then** se marcan como `possible_duplicate`.
2. **Given** un archivo sin artista, **When** `audit`, **Then** se reporta
   `missing_artist` con exit 0 (informativo), o exit 1 si se pasa `--fail-on-issues`.

---

### User Story 4 - Esqueleto TUI de navegación del catálogo (Priority: P2)
Como usuario, quiero abrir una TUI y navegar canciones/álbumes/artistas y ver el
panel de detalles, consumiendo el mismo core que el CLI.
**Why this priority**: valida desde el inicio el principio II (TUI como vista,
no como lógica duplicada) antes de añadir vistas complejas en `006`.
**Independent Test**: `nixomusic` sin argumentos abre la TUI sobre la BD y
permite filtrar con `/`, abrir `Details` con `Enter` y salir con `q`.
**Acceptance Scenarios**:
1. **Given** catálogo escaneado, **When** selecciono una pista en la TUI,
   **Then** el panel Details muestra los mismos campos que `info <id> --format json`.
2. **Given** `NO_COLOR=1` o ausencia de TTY, **When** arranco sin subcomando,
   **Then** se imprime la ayuda y sale con código 0 en vez de fallar.

---

### User Story 5 - Configuración de escaneo (Priority: P3)
Como usuario, quiero configurar carpetas incluidas/excluidas, duración mínima y
ubicación de la base de datos mediante un archivo TOML.
**Acceptance Scenarios**:
1. **Given** `config.toml` con `min_duration_secs = 30`, **When** `scan`, **Then**
   los archivos más cortos se omiten.
2. **Given** `--data-dir <ruta>` y `--config <ruta>`, **When** ejecuto cualquier
   comando, **Then** esas rutas tienen prioridad sobre los valores por defecto
   del sistema.

### Edge Cases
- Rutas con Unicode, espacios, caracteres de control, symlinks circulares y
  unidades extraíbles desconectadas a mitad de escaneo (Ctrl-C limpio).
- Archivos de 0 bytes, tags con fechas inválidas, año fuera de `1..9999`,
  `track`/`disc` en formato `"3/12"` → normalizar a `3`.
- BD bloqueada por otro proceso, migración incompleta o versión futura.
- Valores desconocidos (`<unknown>`, `unknown artist`, `unknown album`,
  `unknown title`) que no deben persistirse como metadatos válidos.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: El CLI DEBE soportar `inspect`, `scan`, `list`, `info`, `audit`, `config` y apertura TUI sin argumentos.
- **FR-002**: DEBE leer tags ID3v1/v2, MP4/iTunes, FLAC/Vorbis y OGG/Opus vía
  `lofty`: título, artista, album_artist, álbum, track, disc, año, duración y
  arte incrustado.
- **FR-003**: DEBE normalizar textos con NFKC + lowercase + colapso de espacios
  para identidad, conservando el valor original para visualización.
- **FR-004**: DEBE persistir el catálogo en SQLite con migraciones versionadas y
  escrituras transaccionales; el esquema DEBE incluir al menos `track`, `artist`,
  `album`, `format`, `playlist` y sus tablas de relación.
- **FR-005**: DEBE detectar cambios por `date_modified` + `size_bytes` para que
  `scan` sea idempotente.
- **FR-006**: DEBE soportar `--format human|json|jsonl` en todos los subcomandos
  no interactivos; errores siempre a `stderr` con códigos de salida documentados.
- **FR-007**: La TUI DEBE construirse sobre los mismos casos de uso que el CLI
  (sin SQL ni lectura de tags en la capa UI).
- **FR-008**: DEBE declarar `MetadataProvider` y `AudioProvider` como traits en
  el dominio, con una única implementación local en esta spec (sin código de red).
- **FR-009**: DEBE respetar la configuración TOML de carpetas incluidas/excluidas,
  duración mínima y ubicación de datos.
- **FR-010**: NO DEBE modificar jamás los archivos de audio en esta spec (solo lectura).
- **FR-011**: DEBE ejecutarse exclusivamente en PC/desktop (Linux, macOS, Windows),
  sin dependencias de APIs móviles.

### Key Entities *(include if feature involves data)*

- **Track**: id estable, ruta, título, artistas[], álbum, track_number,
  disc_number, año, duración, tamaño, `date_modified`, `is_local`, `date_added`.
- **Artist / Album**: entidades canónicas con relaciones N:M y flag `is_local`
  (preparado para el enriquecimiento de `002`).
- **Format**: mime_type, codecs, bitrate, sample_rate, content_length, loudness_db.
- **Playlist / PlaylistTrack**: estructura mínima reservada para specs futuras.
- **ScanConfig**: included_paths, excluded_paths, min_duration_secs, data_dir.
- **AuditReport**: incidencias `{code, path, message}` con códigos estables.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: `scan` sobre 5.000 pistas completa en < 10 s en SSD y un segundo
  `scan` sin cambios produce 0 escrituras en BD.
- **SC-002**: `inspect --format json` produce salida determinista y parseable
  para el 100% de los fixtures de audio soportados.
- **SC-003**: El 100% de los comandos no interactivos separan `stdout`/`stderr`
  y documentan sus códigos de salida.
- **SC-004**: `cargo fmt --check`, `cargo clippy -D warnings` y `cargo test`
  pasan en CI limpio; `#![forbid(unsafe_code)]` en dominio y catálogo.
- **SC-005**: Arranque de TUI < 300 ms con 50.000 tracks en el catálogo.

## Assumptions

- No se requiere reproducción de audio en esta spec: solo inspección, catálogo y
  navegación de metadata.
- `lofty` cubre los formatos objetivo sin dependencias C; si algún formato no
  está cubierto, se documenta el fallback y se excluye del alcance de `001`.
- La BD se guarda en la ubicación de datos estándar del sistema
  (`XDG_DATA_HOME` / `AppData` / `~/Library/Application Support`), sobreescribible
  con `--data-dir`.
- ArchiveTune se usa únicamente como referencia de arquitectura y dominio;
  NixoMusic es una implementación independiente bajo GPL-3.0 y no reutiliza su
  nombre, icono ni código.
