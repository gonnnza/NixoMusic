# Estrategia de ramas — NixoMusic

`blood` es la rama principal. Todo desarrollo nuevo, documentación y pull
requests deben apuntar a `blood`.

| Rama | Rol | Estado |
|------|-----|--------|
| `blood` | Línea principal y destino de CI | Activa |
| `main` | Historial anterior a la migración | Conservada, sin nuevos pushes de trabajo |
| `migracion` | Historial de integración anterior | Conservada, sin nuevos pushes de trabajo |

No se sincronizan los cambios de `blood` de vuelta a las ramas históricas.

## Convención de commits

- `docs(...)`: especificación, contratos, README, ADR.
- `feat(001)`: implementación de la feature `001-local-catalog-core`, por fases TDD.
- `merge: ...`: merges `--no-ff` entre ramas de integración.

Cada fase completada se verifica con `cargo test`, `cargo fmt --check` y
`cargo clippy --workspace --all-targets -- -D warnings` antes de hacer push.
