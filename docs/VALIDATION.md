# Validación de NixoMusic

El desarrollo activo está en `main`. Las etapas de implementación se
documentan en la [hoja de ruta](../specs/ROADMAP.md).

## Verificado en Linux

- Suite automatizada del workspace, formato y Clippy sin errores.
- Revisión de metadatos, exportación opcional de portada sin sobrescritura,
  catálogo SQLite, reescaneo, búsqueda, auditoría, configuración y protección
  contra esquemas futuros.
- Reproducción de WAV PCM, MP3 y FLAC con salida ALSA virtual; las transiciones
  de cola, errores, volumen y pausa tienen pruebas sin hardware.
- MusicBrainz consultado en su API pública. Para YouTube, se comprueban la
  conversión de respuestas y el error sin clave mediante pruebas locales.
- Descarga probada ante un corte y una respuesta parcial en loopback; también
  se prueban publicación sin sobrescritura, tags, retiro de archivos propios y
  ejecución externa con un receptor de prueba.
- Módulos WASM validados con instalación/búsqueda/retirada, rechazo de
  importaciones y límite de ejecución. Alta, pausa y ajustes de la TUI probados
  en una pseudoterminal, incluida la restauración del terminal al salir.
- Benchmarks en release: 5.000 pistas escaneadas en **0,552 s** y 50.000
  pistas visibles en **125 ms**. Datos sintéticos; no garantizan esos tiempos
  en todos los equipos.

## Validaciones que requieren otro entorno

- Ejecutar una búsqueda real con `NIXOMUSIC_YOUTUBE_API_KEY` configurada en
  el entorno, sin subir la clave ni compartirla en el chat.
- Verificar audio audible y cambios de dispositivo de salida en hardware
  real. El CI de Linux, macOS y Windows cubre compilación y tests, no audio
  audible en cada máquina.
- `main` es la única rama de desarrollo y la rama predeterminada del
  repositorio; las ramas históricas se eliminaron tras consolidar el trabajo.
