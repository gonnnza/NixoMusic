<div align="center">

# 🎵 NixoMusic

### Tu música. Tu terminal. Sin distracciones.

**NixoMusic es un reproductor para tu biblioteca local: la explorás, la escuchás y la llevás en una cola, todo desde una ventana de terminal.**

<br>

![NixoMusic — vista de artistas](docs/screenshots/artistas.png)

</div>

---

## Una forma simple de volver a tu música

Sin cuentas. Sin ventanas que se superponen. Sin servicios que decidan qué escuchar.

NixoMusic ordena las canciones que ya están en tu computadora y te deja moverte por ellas con el teclado, con una interfaz tranquila y cuidada.

<div align="center">

| Tu biblioteca, de un vistazo | Tus álbumes |
|:---:|:---:|
| ![Biblioteca](docs/screenshots/biblioteca.png) | ![Álbumes](docs/screenshots/albumes.png) |

| La cola de lo que sigue | Tus descargas |
|:---:|:---:|
| ![Cola de reproducción](docs/screenshots/cola.png) | ![Descargas](docs/screenshots/descargas.png) |

| Todo bajo control |
|:---:|
| ![Ajustes](docs/screenshots/ajustes.png) |

</div>

---

## Lo que sí hace

- 🎧 **Reproducir tu música** y armar la cola de lo que sigue.
- 🔎 **Encontrar artistas, álbumes y canciones** al instante, incluso con bibliotecas grandes.
- ⬇️ **Guardar canciones de fuentes que te permiten descargarlas**, con pausa y reanudación.
- 🧩 **Ampliar el catálogo** con módulos opcionales.
- 🔒 **Dejar tus datos en tu equipo**: nada de cuentas ni seguimiento obligatorio.

## Lo que no hace

- No sube tu música a ningún lado.
- No reproduce contenido protegido ni evade restricciones.
- No te pide claves ni datos personales para escuchar lo que ya tenés.

---

<div align="center">

## 🚀 Cómo ejecutar

### Desde el código fuente

```bash
cargo run --release --features innertube
```

### Binario compilado

```bash
cargo build --release --features innertube
./target/release/nixomusic
```

### Instalar el comando `nixo`

Desde la raíz del proyecto, ejecutá una sola vez:

```bash
./scripts/install-nixo.sh
```

El script crea el enlace `~/.local/bin/nixo`, agrega `~/.local/bin` al `PATH` de bash y zsh si hace falta y compila el binario release cuando todavía no existe. Luego abrí una terminal nueva (o recargá tu shell) y ejecutá:

```bash
nixo
```

Para actualizar el reproductor no hace falta repetir el script: al recompilar con `cargo build --release --features innertube`, `nixo` usa el binario nuevo.

La barra superior muestra **1. Recomendadas**, **2. Descargas**, **3. Buscar**, **4. Ajustes** y **5. Temas**. Recomendadas muestra hasta 20 canciones de YouTube Music: prioriza otros temas de los artistas que ya descargaste, evita repetir tus descargas completas y rellena los espacios con una selección variada. La lista se actualiza después de completar o eliminar descargas en la TUI; también podés actualizarla con `r`. Para abrir tu biblioteca local, elegí **Biblioteca local** en Ajustes (`b`). En las listas, un clic selecciona, la rueda desplaza y un doble clic reproduce la pista.

En Buscar (`3` o `s`), escribí un artista o una canción y pulsá `Enter`. Los resultados de YouTube Music aparecen por páginas, hasta 100 canciones si el proveedor las tiene. Usá `a` para añadir una pista a la cola y `Esc` para volver. `/` sigue filtrando solo la música local.

Para reproducir un resultado, pulsá `Enter` o `p`. También podés abrir la cola con `F4` y elegir una pista. El streaming y las descargas requieren `yt-dlp` y `ffmpeg` en el `PATH` (o `NIXOMUSIC_YTDLP` para indicar otro ejecutable de `yt-dlp`). El audio empieza al llegar los datos, sin guardar una copia en disco salvo que elijas descargarla. Usá `Espacio` para pausar y `F12` o `X` para detener.

Podés agrandar o achicar el panel de portada sin salir de la lista: hacé clic sobre la imagen para alternar el tamaño, usá la rueda sobre la portada o arrastrá el borde que la separa de las canciones. Para guardar una canción que tengas permiso de descargar, pulsá `d` sobre el resultado y confirmá con `Enter`. El archivo queda como `Artista - Canción.mp3`. Si hay portada, queda incrustada y también se guarda como `Artista - Canción.jpg` en la misma carpeta. En `2` podés ver el estado y reproducir el archivo. Para borrar la descarga del disco, seleccionála, hacé clic en **🗑️ Eliminar** o pulsá `Supr`, y confirmá. Si está en curso, pausala primero. Una descarga de YouTube Music se reinicia al reanudarla.

**Multimedia:** `F5` va a la pista anterior, `F6` detiene, `F7` pausa o reanuda y `F8` va a la siguiente. Si `Fn` envía eventos multimedia a la terminal, NixoMusic los interpreta según su función (incluido el volumen); si el sistema los intercepta, usá las `F` sin `Fn` o `N`, `X`, `Espacio` y `n`. Los atajos `F9`–`F12` siguen disponibles. Pulsá `?` para ver la ayuda.

En Linux, la TUI sincroniza el volumen y el silencio con la salida de audio predeterminada mediante PipeWire (`wpctl`) o PulseAudio (`pactl`). `+`, `-` y las teclas multimedia de volumen actúan sobre el sistema. Si ninguno está disponible, se usa el volumen interno del reproductor.

En **Temas** (`5` o `t`), usá `↑`/`↓` para recorrer y previsualizar los **103 temas disponibles**, como **Catppuccin Mocha**, **Tokyo Night**, **Gruvbox Dark**, **Nord**, **Dracula** o **Solarized**. `Enter` guarda el tema para la próxima sesión. `Esc` cancela sin cambiarlo; también podés ir directamente a otra pestaña con `1`–`4` o haciendo clic en la barra superior.

### Opciones de línea de comandos

```bash
nixomusic [OPTIONS] [COMMAND]

Comandos disponibles:
  play /ruta/archivo.mp3      - Reproduce un archivo local
  scan /ruta/directorio       - Escanea directorios y actualiza la BD
  list                        - Lista pistas del catálogo
  info [id o ruta]            - Muestra detalles de una pista
  audit [ruta]                - Audita tags faltantes y duplicados
  config show                 - Muestra la configuración actual
  metadata search --provider Youtube "Artista"  - Consulta proveedores online

Opciones globales:
  --format human|json|jsonl   (default: human)
  -v, --verbose               - Modo verboso
  --quiet                     - Modo silencioso
```

**Abrilo en tu terminal y tu música aparece.**

*Proyecto independiente de código abierto · Licencia GPL-3.0*

</div>
