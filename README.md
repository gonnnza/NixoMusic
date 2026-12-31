# NixoMusic

Suite de música para **PC/desktop** (Linux, macOS, Windows), construida en **Rust**
y desarrollada mediante [GitHub Spec Kit](https://github.com/github/spec-kit)
(Spec-Driven Development) con integración para **OpenCode**.

> **Estado**: implementando `001-local-catalog-core` (TDD por fases).
> Completadas **Phase 1 (Setup)** y **Phase 2 (Foundational)**: workspace Rust,
> `core` (dominio puro + traits), `catalog` (SQLite WAL + migraciones
> transaccionales propias), `io` (`lofty`, `walkdir`, `toml`) y esqueleto de
> `app`/`cli`. Disponibles: `inspect`, `scan`, `list`, `info`, `audit` y
> `config show|init` y una TUI para navegar el catálogo local.
> Nota técnica: se descartó `refinery` por conflicto `links = "sqlite3"` con
> `rusqlite 0.44.0`; ver `specs/001-local-catalog-core/research.md` R-004.

## Referencia y alcance

Toma como **referencia arquitectónica** a [ArchiveTune](https://github.com/rukamori/ArchiveTune)
(separación catálogo/caché, normalización de metadata, proveedores intercambiables),
pero es una implementación **independiente y clean-room**: no comparte código,
nombre ni marca, y no tiene objetivos móviles (sin `MediaStore` ni `Media3`).

- **Licencia**: GPL-3.0 (ver `LICENSE`).
- **Plataforma**: exclusivamente PC/desktop.
- **Fuentes planificadas**: archivos locales, proveedor YouTube Music/Innertube
  (opt-in, sin evasión de protecciones técnicas), módulos/plugins y adaptador a
  descargador externo.

## Hoja de ruta

| Spec | Alcance |
|------|---------|
| [`001-local-catalog-core`](specs/001-local-catalog-core/spec.md) | Catálogo local + CLI determinista + esqueleto TUI (MVP) |
| `002-provider-metadata` | Traits de proveedores + metadata online opt-in |
| `003-offline-downloads` | Descargas resumables con tags reales e índice SQLite |
| `004-external-downloader` | Adaptador seguro a descargador externo |
| `005-plugin-modules` | Módulos de proveedor (JSON-RPC / WASM) |
| `006-tui-complete` | TUI completa |

Ver [`specs/ROADMAP.md`](specs/ROADMAP.md) para las decisiones de alcance (ADR).

## Desarrollo con Spec Kit + OpenCode

```bash
uv tool install specify-cli
specify init . --integration opencode
```

Dentro de OpenCode, los comandos instalados en `.opencode/commands/` permiten:

```
/speckit.constitution   # principios (specs ya ratificadas en .specify/memory/)
/speckit.specify        # especificación de una feature
/speckit.clarify        # resolver ambigüedades
/speckit.plan           # research.md, data-model.md, contracts/, quickstart.md
/speckit.tasks          # tasks.md
/speckit.implement      # implementación
/speckit.converge       # convergencia y verificación
```

**Constitución**: [`.specify/memory/constitution.md`](.specify/memory/constitution.md)
**Tareas de `001`**: [`specs/001-local-catalog-core/tasks.md`](specs/001-local-catalog-core/tasks.md)
**Contratos de `001`**: [`specs/001-local-catalog-core/contracts/`](specs/001-local-catalog-core/contracts/)
**Ramas**: [`docs/BRANCHES.md`](docs/BRANCHES.md)

El desarrollo activo vive en [`blood`](https://github.com/gonnnza/NixoMusic/tree/blood).

## Verificación local

```bash
cargo test -p nixomusic-core -p nixomusic-catalog -p nixomusic-io
cargo fmt --check
cargo clippy --all-targets -- -D warnings
```

## Uso rápido

```bash
cargo run -- inspect cancion.mp3 --format json
cargo run -- play cancion.flac
cargo run -- scan /ruta/a/musica
cargo run -- list --artist "Artista" --format jsonl
cargo run -- audit --fail-on-issues
cargo run -- config init
cargo run -- config show
cargo run --
```

Ver la [guía de validación](specs/001-local-catalog-core/quickstart.md) y el
[contrato CLI](specs/001-local-catalog-core/contracts/cli.md) para más ejemplos.

`audit` revisa el catálogo local. `--fail-on-issues` devuelve código `1`
si encuentra incidencias. `config init` no sobrescribe archivos existentes.

La TUI se inspira en el navegador de [rmpc](https://github.com/mierak/rmpc):
grupos, pistas y vista previa en tres columnas cuando hay espacio. Usá `1/2/3`
para alternar entre pistas, artistas y álbumes; `h/l` o `←/→` para cambiar de
panel; `j/k` o `↑/↓` para moverte; `/` para filtrar y `Enter` para entrar al
panel o abrir los detalles. `r` reescanea `included_paths` y `q` sale.
Sin terminal interactiva o con `NO_COLOR=1`, se muestra la ayuda.
La TUI reproduce desde el catálogo local: `a` añade una pista a la cola,
`p` la reproduce, `4` abre la cola y `d` quita una entrada pendiente.
`Espacio` pausa o reanuda; `n/N` cambia de pista; `+/-` ajusta el volumen
y `s` detiene. La cola dura lo que dure la sesión.

`play` reproduce WAV PCM, MP3 y FLAC directamente en la salida predeterminada,
sin MPD ni catálogo; `Ctrl-C` lo interrumpe. En Linux, para compilar el
binario se necesitan las cabeceras de ALSA (`libasound2-dev` en Debian/Ubuntu)
y `pkg-config`.

## Metadatos online

```bash
cargo run -- metadata search musicbrainz "Da Funk" --format json
cargo run -- metadata search youtube "Da Funk" --format json
cargo run -- metadata match musicbrainz ID_LOCAL --format json
```

YouTube requiere `NIXOMUSIC_YOUTUBE_API_KEY` en el entorno. No guardes la
clave en el repositorio. Las consultas son explícitas: `match` solo sugiere
una coincidencia, sin cambiar el catálogo ni los archivos.

## Descargas offline

```bash
cargo run -- download add https://ejemplo.org/cancion.flac --name cancion.flac
cargo run -- download resume 1
cargo run -- download pause 1
cargo run -- download list
cargo run -- download tag 1 --title "Canción" --artist "Artista"
```

Usá URLs directas de fuentes que permitan la descarga. La TUI abre la cola
con `5`, añade con `a`, reanuda con `r` y pausa con `x`. Con `6` ves los
ajustes efectivos sin mostrar secretos. Los archivos terminados se pueden
reproducir con `Enter`. Para delegar a una aplicación que acepte `-- URL`,
configurá `external_downloader` y usá `download external URL`.

## Módulos WASM

```bash
cargo run -- plugin install mi-proveedor proveedor.wasm
cargo run -- plugin search mi-proveedor "consulta" --format json
cargo run -- plugin list
```

El [ABI de módulos](specs/005-plugin-modules/spec.md) no permite importaciones
del host ni acceso directo a archivos, red o credenciales.
