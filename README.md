# NixoMusic

Suite de música para **PC/desktop** (Linux, macOS, Windows), construida en **Rust**
y desarrollada mediante [GitHub Spec Kit](https://github.com/github/spec-kit)
(Spec-Driven Development) con integración para **OpenCode**.

> **Estado**: en fase de especificación. Aún no hay código fuente Rust;
> este repositorio contiene la constitución, las specs y los contratos de diseño.
> La implementación comienza tras `/speckit.tasks`.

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
**Contratos de `001`**: [`specs/001-local-catalog-core/contracts/`](specs/001-local-catalog-core/contracts/)
