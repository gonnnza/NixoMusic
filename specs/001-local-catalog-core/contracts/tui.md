# Contract: TUI (001 — Esqueleto)

Título: `NixoMusic` | Motor: `ratatui 0.30.2` + `crossterm 0.29.0` sobre `tokio`.

## Regla arquitectónica
La TUI consume `list_tracks`, `get_track_info` y `ScanUseCase` de `nixomusic-app`; la entrada de la aplicación configura sus adaptadores, sin consultas SQL ni llamadas a `lofty` en la UI (FR-007, Principio II). *Details* usa los mismos campos que `info <id> --format json`.

## Vistas de `001`
| Vista | Contenido |
|---|---|
| `Library` | Navegador inspirado en rmpc: grupos, pistas y vista previa en pantallas ≥90 columnas; dos paneles desde 60 y uno en terminales más angostas. |
| `Details` | Panel con los campos de `TrackMetadata` + `Format` + `missing_tags` |

## Atajos
| Tecla | Acción |
|---|---|
| `1/2/3` | Cambiar entre pistas, artistas y álbumes |
| `←/→`, `h/l` | Mover el foco entre grupos y pistas |
| `↑/↓`, `j/k` | Mover selección |
| `/` | Filtro por título, artista o álbum (`Esc` cancela, `Enter` aplica) |
| `Enter` | Desde grupos, enfocar las pistas; desde pistas, abrir *Details* |
| `Esc`, `Backspace` | Volver a `Library` |
| `r` | Re-escaneo de las rutas configuradas (muestra progreso en barra) |
| `q`, `Ctrl-C` | Salir limpiamente (cierra BD) |

## Fallback sin TTY / NO_COLOR
Si stdin o stdout no son terminales, o `NO_COLOR=1`, se muestra la ayuda y se sale con código `0` sin abrir el catálogo (US4.2).

## Estado y eventos
```text
EventStream (crossterm) ─┐
                         ├─> AppState { view, selected, filter, catalog_snapshot }
Tick 60ms ───────────────┘        │
                                  └─> UseCases ─> Core ─> Catalog adapter
```
Las consultas y el escaneo corren en `tokio::task::spawn_blocking`. Durante el
descubrimiento inicial se muestra un estado indeterminado; luego la barra
indica cuántos archivos se procesaron. Al salir se restaura el terminal y se
solicita cancelar cualquier escaneo que aún no haya empezado a escribir.
