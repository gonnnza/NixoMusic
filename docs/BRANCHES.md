# Estrategia de ramas — NixoMusic

**`main` es la única rama activa.** Todo el trabajo consolidado (catálogo
local, CLI, TUI, reproducción, metadatos, descargas y módulos WASM) vive en
`main` con un historial lineal organizado por funcionalidad.

## Historial

Las ramas `blood`, `migracion` y `blood-backup-pre-split` se eliminaron después
de consolidar y verificar el trabajo en `main`. El historial anterior completo
permanece como etiqueta local `archive/pre-main-cleanup` y en el reflog de Git
de la máquina de desarrollo durante el periodo de retención local.

## Convención de commits

- `docs(...)`: especificación, contratos, README, ADR.
- `feat(NNN)`: implementación de una feature Spec Kit, por fases TDD.
- `fix(...)`, `test(...)`, `chore(...)`: correcciones, pruebas y mantenimiento.

Cada commit funcional se verifica con `cargo test`, `cargo fmt --check` y
`cargo clippy --workspace --all-targets -- -D warnings` antes de publicar.
