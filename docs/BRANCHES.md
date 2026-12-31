# Estrategia de ramas — NixoMusic

Orden acordado (2026-12-31): **todo a `main` → rama `migracion` → merge de `blood`**.

| Rama | Rol | Estado |
|------|-----|--------|
| `main` | Línea principal: specs, documentación y avances verificados | Contiene Phase 1 + Phase 2 de `001` |
| `migracion` | Rama de trabajo para la migración/refactorización del proyecto | Creada desde `main`, recibe `blood` |
| `blood` | Rama de integración con ajustes de documentación y trazabilidad de ramas | Mergeada en `migracion` y `main` |

## Flujo de merges

```text
main ──▶ migracion ──▶ blood ──(merge --no-ff)──▶ migracion ──(merge --no-ff)──▶ main
```

## Convención de commits

- `docs(...)`: especificación, contratos, README, ADR.
- `feat(001)`: implementación de la feature `001-local-catalog-core`, por fases TDD.
- `merge: ...`: merges `--no-ff` entre ramas de integración.

Cada fase completada se verifica con `cargo test`, `cargo fmt --check` y
`cargo clippy --all-targets -D warnings` antes de hacer push (Constitución III y CI).
