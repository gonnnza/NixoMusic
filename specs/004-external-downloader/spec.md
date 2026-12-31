# 004 — Adaptador de descargador externo

**Estado**: adaptador CLI disponible para ejecutables que acepten `-- URL`.

- El usuario configura `external_downloader` con una ruta absoluta a un
  ejecutable instalado de confianza. No se buscan programas en `PATH` ni se
  mandan órdenes a un shell.
- `download external URL` entrega una URL directa autorizada como un solo
  argumento, después de `--`. En Windows solo se aceptan `.exe`, no scripts
  `.bat` o `.cmd`. El binario debe admitir ese contrato.
- Una ejecución fallida produce código no cero. El adaptador no registra
  la salida de terceros, quita la clave de YouTube del entorno del hijo e
  inicia el ejecutable en `downloads/external`.
  No se automatizan cookies, desafíos ni evasión de protecciones.
