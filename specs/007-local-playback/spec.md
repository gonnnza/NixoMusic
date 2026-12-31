# Feature Specification: Reproducción local integrada

**Feature**: `007-local-playback`  
**Created**: 2026-12-31 | **Status**: Draft

NixoMusic debe reproducir archivos locales en PC sin depender de MPD o de un
reproductor externo. El catálogo y el navegador ya entregados en `001` siguen
siendo la entrada para seleccionar música. Esta etapa precede a los
proveedores online.

## Escenarios y pruebas

### US1 — Escuchar un archivo local (P1)

**Dado** un archivo soportado y un dispositivo de salida disponible, **cuando**
el usuario ejecuta `nixomusic play <archivo>` en terminal o selecciona reproducir
en la TUI, **entonces** el audio se inicia en el dispositivo predeterminado del
sistema y el archivo no se modifica. El comando explícito finaliza al terminar
la pista y permite interrumpirla con `Ctrl-C`.

**Prueba independiente**: un WAV PCM sintético inicia y llega a fin de pista;
la lógica se verifica con una salida de prueba, y el audio real se valida
aparte con un dispositivo disponible.

### US2 — Gestionar una cola en la TUI (P1)

**Dadas** varias pistas del catálogo, **cuando** el usuario las agrega a la cola,
**entonces** aparecen en el orden elegido y se reproducen de forma consecutiva.
Puede quitar una entrada pendiente sin borrar la pista del catálogo.

**Prueba independiente**: agregar tres pistas, quitar la segunda, iniciar la
primera y verificar que al terminar comienza la tercera.

### US3 — Controlar la reproducción (P2)

**Dada** una pista activa, **cuando** el usuario usa los controles, **entonces**
puede pausar, reanudar, saltar y ajustar el volumen. El encabezado muestra la
pista y el estado actual sin bloquear la navegación.

**Prueba independiente**: simular la transición reproducción → pausa →
reanudación → salto y comprobar la pista y el estado de la cola.

## Requisitos

- **FR-001**: reproducción local integrada en Rust para PC, sin MPD ni binario
  externo. Mínimo inicial: WAV PCM, MP3 y FLAC; otros formatos quedan sujetos
  a verificación del motor.
- **FR-002**: `play <archivo>` no necesita catálogo ni inicia red; la TUI
  permite reproducir una selección y agregarla a la cola.
- **FR-003**: preservar orden y estado de la cola en la sesión; salir detiene
  el audio. No se agrega un daemon ni reproducción en segundo plano.
- **FR-004**: exponer controles de pausa, reanudación, siguiente, anterior y
  volumen, separando el estado del reproductor de la vista.
- **FR-005**: informar archivo ilegible, decodificación fallida o dispositivo
  no disponible sin cerrar la biblioteca. Nunca borrar ni editar el audio.
- **FR-006**: conservar los atajos de navegación existentes o documentar
  cualquier conflicto antes de cambiar el contrato.

## Entidades clave

- **QueueEntry**: referencia a una pista local con identidad propia dentro de la
  cola, para permitir que la misma pista aparezca más de una vez.
- **PlaybackState**: estado parado, reproduciendo, pausado o con error; pista
  actual, posición y volumen.

## Criterios de éxito

- **SC-001**: una prueba determinista verifica el orden de la cola y el avance
  al terminar cada pista, sin generar audio real en CI.
- **SC-002**: la validación manual reproduce WAV, MP3 y FLAC sin red en un equipo
  con salida de audio disponible; se registra por plataforma probada.
- **SC-003**: los errores de archivo o dispositivo dejan operativos el
  catálogo y la navegación; probar ambos casos.
