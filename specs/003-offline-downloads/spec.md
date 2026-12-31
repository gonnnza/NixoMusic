# 003 — Cola de descargas offline

**Estado**: cola, transferencia, etiquetado explícito y vista en TUI
implementados. La reanudación HTTP se valida con un servidor local de prueba;
la entrada de producción exige TLS y no altera los tags originales por defecto.

- `download add URL --name cancion.flac` encola sin red. `download resume ID`
  ejecuta en primer plano; `download pause ID` puede invocarse desde otra
  terminal; `download list` consulta SQLite sin red.
- `download remove ID` quita solo el registro y los archivos gestionados
  del trabajo. Un bloqueo impide borrarlos mientras otra sesión los descarga.
- Solo URLs directas HTTPS de fuentes que permiten descarga. No se admiten
  credenciales, query ni redirecciones. Se exige una longitud conocida de
  hasta 1 GiB. No hay resolución de streams de YouTube Music.
- Si el servidor admite rangos y presenta el mismo `ETag` fuerte, la descarga
  continúa en el offset comprobado. Si devuelve el archivo entero, se
  reinicia sin mezclar bytes. Una pausa se aplica en el siguiente punto de control.
- El índice vive en `downloads/downloads.db`; el directorio por ID evita que
  dos trabajos escriban el mismo destino. Se valida el formato, se preservan
  los bytes y tags originales, y se publica sin sobrescribir otro archivo.
- La vista `5` en la TUI permite ver estados y progreso, reanudar (`r`),
  pausar (`x`), añadir URLs (`a`) y escuchar archivos terminados (`Enter`).
- `download tag ID --title ... --artist ... --album ...` modifica únicamente
  el archivo completo gestionado, mediante una copia temporal y un reemplazo.

**Verificación**: pruebas sin red para persistencia, validación, rango,
pausa y continuación exacta. Un archivo parcial nunca se abre desde la TUI.
