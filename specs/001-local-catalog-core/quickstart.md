# Quickstart: Validación de `001-local-catalog-core`

Guía de validación de extremo a extremo (no incluye implementación; los comandos se ejecutan una vez completado `/speckit.implement`).

## Prerrequisitos
- Rust 1.89 o más reciente, `cargo` en `PATH` y un compilador C para SQLite embebido.
- Red solo para obtener dependencias de compilación si no están en caché; el binario funciona sin red.
- SO: Linux, macOS o Windows (PC/desktop exclusivamente).

## Setup
```bash
cargo build --release
cargo test --locked --workspace --all-targets
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets -- -D warnings
```

## Escenarios de validación

| # | Comando | Resultado esperado | Criterio |
|---|---|---|---|
| 1 | `nixomusic inspect fixtures/song.flac --format json` | JSON con `title`, `artist`, `duration_secs`, `format`; `stdout` sin texto extra; no crea `catalog.db` | US1, SC-002 |
| 2 | `nixomusic inspect fixtures/corrupt.mp3 --format json` | `stdout` vacío, error JSON en `stderr` con `code=READ_ERROR` o `PARSE_ERROR`, exit `3` | US1.2, cli.md |
| 3 | `nixomusic --data-dir /tmp/opencode/nx-qa scan fixtures/library` | `inserted=3`, `errors=[]`, se crea `catalog.db` | US2.1 |
| 4 | repetir el comando 3 | `unchanged=3`, `inserted=0`, `updated=0` (idempotencia) | SC-001, US2.1 |
| 5 | `nixomusic list --artist "A" --format jsonl` | una línea JSON por pista coincidente, sin cabeceras | FR-006 |
| 6 | `nixomusic info <id> --format json` | mismo conjunto de campos que el panel *Details* de la TUI | US4.1, FR-007 |
| 7 | renombrar un archivo y repetir `scan` | `updated=1`, mismo `id` (gracias a `local_music_alias`), sin duplicados | US2.2, data-model.md |
| 8 | `nixomusic audit fixtures/library --format json` | `issues` con códigos estables; exit `0`; con `--fail-on-issues`, exit `1` | US3 |
| 9 | `nixomusic config show` y `config init` | muestra config efectiva y crea `config.toml` sin sobrescribir | US5 |
| 10 | `nixomusic` con TTY + `nixomusic` con `stdout` redirigido | TUI navegable con `/` y `Enter`; sin TTY imprime ayuda y exit `0` | US4, tui.md |
| 11 | forzar migración de versión futura en DB de prueba | exit `4`, `DB_VERSION_AHEAD` en `stderr`, BD intacta | US2.4, R-004 |

## Rendimiento (SC-001 / SC-005)
```bash
cargo build --locked --release
cargo test --locked --release -p nixomusic --test perf -- --ignored --nocapture
python3 scripts/bench_tui.py  # POSIX: usa una pseudoterminal de 100×24
```

Objetivos: `<10 s` para escanear 5.000 pistas y `<300 ms` hasta mostrar 50.000
pistas en la TUI. Los benchmarks miden y reportan tiempos, no bloquean CI por
variación del entorno. Los fixtures y el catálogo se crean en temporales.

Referencia de validación en Linux (release, datos sintéticos): **0,552 s** para
el primer escaneo y **125 ms** hasta mostrar el catálogo. No son garantías
para otros sistemas o bibliotecas reales.

## Referencias
- Contrato CLI y códigos de salida: [`contracts/cli.md`](./contracts/cli.md)
- Traits de dominio: [`contracts/domain-traits.md`](./contracts/domain-traits.md)
- Contrato TUI: [`contracts/tui.md`](./contracts/tui.md)
- Esquema y reglas: [`data-model.md`](./data-model.md)
- Decisiones técnicas: [`research.md`](./research.md)
