# Contract: TUI (001 — Esqueleto)

Título: `NixoMusic` | Motor: `ratatui 0.30.2` + `crossterm 0.29.0` sobre `tokio`.

## Regla arquitectónica
La TUI **solo** consume casos de uso de `nixomusic-app` (`list_tracks`, `get_track_info`, `scan_library`). No abre SQLite ni llama a `lofty` directamente (FR-007, Principio II). Los datos mostrados en *Details* son idénticos a `info <id> --format json`.

## Vistas de `001`
| Vista | Contenido |
|---|---|
| `Library` | Lista filtrable de pistas del catálogo (título, artista, álbum, año, duración) |
| `Details` | Panel con los campos de `TrackMetadata` + `Format` + `missing_tags` |

## Atajos
| Tecla | Acción |
|---|---|
| `↑/↓`, `j/k` | Mover selección |
| `/` | Modo filtro (escribe; `Esc` cancela, `Enter` aplica) |
| `Enter` | Abrir *Details* de la pista seleccionada |
| `Esc`, `Backspace` | Volver a `Library` |
| `r` | Re-escaneo de las rutas configuradas (muestra progreso en barra) |
| `q`, `Ctrl-C` | Salir limpiamente (cierra BD) |

## Fallback sin TTY / NO_COLOR
Si `!std::io::stdout().is_terminal()` o `NO_COLOR=1`: imprimir ayuda de uso y salir con código `0` (US4.2). En `NO_COLOR` con TTY válido, la TUI se renderiza sin códigos de color.

## Estado y eventos
```text
EventStream (crossterm) ─┐
                         ├─> AppState { view, selected, filter, catalog_snapshot }
Tick 60ms ───────────────┘        │
                                  └─> UseCases ─> Core ─> Catalog adapter
```
El renderizado ocurre solo tras evento o tick; sin operaciones bloqueantes en el hilo de UI (el escaneo corre en `tokio::task::spawn_blocking`).
