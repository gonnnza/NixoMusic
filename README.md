# NixoMusic

Reproductor de música para terminal con catálogo local, búsqueda en YouTube Music, cola de reproducción y descargas para escuchar sin conexión.

![NixoMusic: 20 canciones recomendadas y panel de portada](docs/screenshots/recomendadas.png)

[Instalación](#instalación) · [Controles](#biblioteca-y-reproducción) · [Descargas](#descargas) · [Capturas](#capturas)

## Instalación

Se requiere Rust estable con Cargo y un compilador C para SQLite. En Linux, la salida de audio requiere los encabezados de ALSA y `pkg-config` (`libasound2-dev` en Debian y Ubuntu). La compilación no requiere una clave de YouTube.

```sh
cargo build --locked --release --features innertube
./target/release/nixomusic
```

Para usar `nixo` como comando en bash o zsh, ejecute `./scripts/install-nixo.sh` desde la raíz del repositorio y abra una terminal nueva. El script enlaza el binario compilado desde `~/.local/bin`; si se mueve el repositorio, vuelva a crear el enlace. En Windows, ejecute `target\release\nixomusic.exe`.

Los ejemplos usan `nixomusic` en el `PATH`. Si se instaló el enlace, sustituya ese nombre por `nixo`; si no, invoque directamente el binario compilado.

`yt-dlp` y `ffmpeg` se necesitan para reproducir o descargar canciones en línea. `NIXOMUSIC_YTDLP` permite indicar el ejecutable de `yt-dlp`. La búsqueda de YouTube Music, la reproducción local y las descargas desde enlaces HTTPS directos no dependen de esos dos programas.

## Biblioteca y reproducción

```sh
nixomusic scan ./musica
nixomusic list --artist "Artista" --format json
nixomusic play ./musica/cancion.flac
```

El escaneo indexa archivos sin modificar su contenido. En la TUI, **4. Ajustes → Biblioteca local** (`b`) abre el catálogo; `F2` y `F3` abren las vistas de artistas y álbumes. `/` filtra la biblioteca y `r` escanea las carpetas configuradas.

| Tecla | Vista |
|---|---|
| `S` o `s` | **Buscar**: escribe un título o artista y confirma con `Enter`. Se cargan hasta 100 resultados por páginas. |
| `1` | **Recomendadas**: hasta 20 canciones; da prioridad a otros temas de artistas con descargas completas. `r` actualiza la lista. |
| `2` | **Descargas**: estado de la cola y reproducción de archivos completos. |
| `3` o `t` | **Temas**: recorre los 103 temas con `↑`/`↓`, guarda con `Enter` o cancela con `Esc`. Cambiar de pestaña no guarda la vista previa. |
| `4` | **Ajustes**: muestra la configuración efectiva y permite acceder a la biblioteca local. |
| `F4` | **Cola**: elige una pista para reproducirla o retírala con `Supr`. |

En las listas, un clic selecciona y la rueda desplaza. En Buscar y Recomendadas, `Enter`, `p` o un doble clic reproducen; `a` añade a la cola. El audio en línea se reproduce en streaming sin guardar una copia permanente. La portada se ajusta sin salir de la lista: clic para alternar el tamaño, rueda sobre la imagen para graduarlo o arrastre del borde divisorio.

En **Kitty y Ghostty**, las portadas de Buscar y Recomendadas se dibujan como imágenes, hasta 768 px de lado si la fuente tiene suficiente resolución. En otras terminales, o dentro de tmux y Screen, se muestran con bloques de color. `NIXOMUSIC_COVER_GRAPHICS=0` permite usar esa vista de respaldo también en terminales compatibles.

Los controles multimedia son `F5` anterior, `F6` detener, `F7` pausar o reanudar y `F8` siguiente. También funcionan `N`, `X`, `Espacio` y `n`, respectivamente. `F9`–`F12` siguen disponibles y `?` muestra los atajos. Las teclas multimedia físicas funcionan si la terminal transmite sus eventos. En Linux, `+` y `-` ajustan la salida predeterminada con PipeWire (`wpctl`) o PulseAudio (`pactl`); si no hay un mezclador compatible, ajustan el volumen interno.

### Modos de reproducción

Pulsa `m` o el botón **Modo** para cambiar entre **Una canción** (se detiene al terminar), **Lista** (sigue en orden) y **Continua** (añade canciones relacionadas al terminar la lista, si encuentra más). `z` o **Azar** mezcla el orden de la lista sin volver a elegir una entrada ya recorrida. Comprueba el modo y el estado del azar en el reproductor.

En Lista y Continua, iniciar una pista desde la biblioteca, los resultados o Descargas carga esa lista en la cola de la sesión, comenzando en la selección. Para reproducir una cola armada manualmente con `a`, ábrela con `F4`. La continuación de pistas locales utiliza el catálogo, sin consultar servicios en línea.

## Descargas

Descarga únicamente desde fuentes autorizadas. En un resultado de Buscar o Recomendadas, `d` abre la confirmación. El audio se guarda como `Artista - Canción.mp3` y, si hay portada, se incrusta y también se guarda como `Artista - Canción.jpg`. Cada descarga tiene su propia carpeta.

En **2. Descargas**, `Enter` reproduce un archivo completo, `r` inicia o reanuda, `x` pausa y **Eliminar** (`Supr`) solicita confirmación antes de borrar los archivos gestionados. Una descarga de YouTube Music vuelve a empezar al reanudarse. Las URLs HTTPS directas con rangos y el mismo `ETag` fuerte pueden continuar desde el último byte guardado.

Al seleccionar una descarga completa, se muestra su portada sin conexión: primero se busca el JPG guardado y, si no está disponible, se usa la imagen incrustada en el audio. El panel se ajusta con el ratón igual que en Buscar.

## Comandos y configuración

```sh
nixomusic --help
nixomusic inspect ./musica/cancion.flac --format json
nixomusic metadata search innertube "Daft Punk" --limit 8
nixomusic config init --path ./config.toml
nixomusic --config ./config.toml config show
```

`metadata search youtube` utiliza la API oficial y requiere `NIXOMUSIC_YOUTUBE_API_KEY`; `metadata search innertube` no usa esa clave. Las consultas en línea envían los términos necesarios al proveedor. El catálogo local, las descargas y los temas se guardan en el directorio de datos configurable mediante `--data-dir`.

## Capturas

Capturas de la TUI con datos de demostración.

| Búsqueda en YouTube Music | Portada ampliada en la misma lista |
|:---:|:---:|
| ![Resultados de búsqueda con portada al lado](docs/screenshots/buscar.png) | ![Panel de portada ampliado sin ocultar los resultados](docs/screenshots/portada.png) |
| **Biblioteca local** | **Descargas** |
| ![Pistas locales con vista previa](docs/screenshots/biblioteca.png) | ![Cola de descargas con estados y acciones](docs/screenshots/descargas.png) |

<details>
<summary>Ver artistas, álbumes, cola, ajustes y temas</summary>

| Artistas | Álbumes |
|:---:|:---:|
| ![Biblioteca agrupada por artista](docs/screenshots/artistas.png) | ![Biblioteca agrupada por álbum](docs/screenshots/albumes.png) |
| **Cola de reproducción** | **Ajustes** |
| ![Cola de la sesión](docs/screenshots/cola.png) | ![Configuración y acceso a la biblioteca](docs/screenshots/ajustes.png) |

![Selector con vista previa del tema Nord](docs/screenshots/temas.png)

</details>

## Documentación

- [Contrato de la CLI](specs/001-local-catalog-core/contracts/cli.md)
- [Guía completa de la TUI](specs/006-tui-complete/spec.md)
- [Arquitectura y especificaciones](specs/ROADMAP.md)
- [Validación y pruebas](docs/VALIDATION.md)
- [Colaboración](docs/BRANCHES.md)

Licencia [GPL-3.0](LICENSE).
