# 006 — TUI de biblioteca, cola, descargas y ajustes

**Estado**: vistas y controles implementados para el alcance de escritorio.

- `1/2/3`: biblioteca por pista, artista o álbum con vista previa. `Enter`
  abre detalles; `/` aplica un filtro. En terminales estrechas se muestran
  menos columnas sin perder el acceso a las vistas.
- `4`: cola de sesión y controles integrados. `Espacio` pausa/reanuda,
  `n/N` cambia de pista y `+/-` cambia el volumen.
- `5`: estado, tamaño y progreso de descargas. `a` encola una URL directa
  autorizada, `r` inicia/reanuda, `x` pausa y `Enter` reproduce la descarga completa.
- `6`: muestra rutas y ajustes efectivos; las claves se indican como
  configuradas o ausentes, nunca se muestran. Los cambios se hacen en
  `config.toml`, sin editarlo implícitamente desde la TUI.

La TUI no añade reproducción de streams remotos ni gráficos o carátulas de
terminal al alcance actual. Las consultas a proveedores son comandos
explícitos y no se disparan al navegar la biblioteca.
