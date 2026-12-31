# Implementation Plan: Reproducción local integrada

**Feature**: `007-local-playback` | **Spec**: [spec.md](./spec.md) | **Estado**: en implementación

## Contexto técnico

- Rust 2024, CLI y TUI existentes. Probar Rodio 0.23 con `playback`, `wav`, `mp3`
  y `flac` como primer motor; desactivar capturas y decodificadores no requeridos.
- Rodio usa CPAL para la salida del sistema. En Linux la compilación con ALSA
  requiere cabeceras de desarrollo y `pkg-config`; incorporar esa dependencia
  al CI de la fase de reproducción, no al catálogo aislado.
- Sin migración de SQLite. La cola y el volumen viven en memoria durante la
  sesión; las pistas del catálogo se referencian por su ruta local.

## Constitución

- **Dominio aislado**: el modelo de cola y las transiciones se prueban sin abrir
  archivos ni el dispositivo. El adaptador de audio es reemplazable en pruebas.
- **CLI/TUI**: `play` y la acción de reproducción en la TUI comparten el
  servicio. No hay un proceso persistente para controlar una TUI desde otro CLI.
- **Integridad**: abrir archivos solo en lectura; no usar shell, red ni
  credenciales. Si falta dispositivo, mostrar un error y conservar la biblioteca.
- **TDD y escritorio**: pruebas de transición sin hardware y verificación
  manual por plataforma antes de afirmar compatibilidad de audio.

## Fases

1. **Servicio y CLI**: definir transiciones de la sesión; probar fin de pista,
   fallo y cancelación con salida simulada. Integrar el motor y `play <archivo>`.
2. **Cola y TUI**: agregar y quitar entradas, navegar sin perder la pista actual
   y avanzar al acabar. Mantener las operaciones de audio fuera del renderizado.
3. **Controles y validación**: pausa, reanudación, anterior, siguiente y volumen.
   Probar WAV PCM, MP3 y FLAC en un dispositivo real y registrar resultados.

## Contrato propuesto

`play <archivo>` abre la salida predeterminada solo después de validar y
decodificar el archivo. Termina con éxito al agotar la pista; un fallo de archivo
o salida devuelve código `3` y un error por `stderr`. En la TUI, reservar
`Enter` para navegación/detalles; los atajos de audio serán independientes.

## Validación del primer incremento

- `nixomusic play <archivo>` ya está disponible. No crea `catalog.db`.
- Se probó la decodificación y el fin de pista de WAV PCM, MP3 y FLAC en Linux
  con una salida ALSA virtual (`null`); aún no se verificó audio audible ni
  ejecución en Windows o macOS.
- La cola de sesión y sus controles están implementados. El orden, la pausa,
  el volumen, el salto, el fin de pista y los errores de archivo/dispositivo
  se verifican con una salida simulada en `crates/app/src/playback.rs`.
- Para una prueba audible: indexar una carpeta con WAV, MP3 y FLAC, abrir la
  TUI, agregar las tres pistas con `a`, abrir `4`, iniciar con `Enter` y
  verificar audio, pausa, volumen y avance. Registrar la plataforma y el
  dispositivo. No se considera validada una plataforma por compilar en Linux.
