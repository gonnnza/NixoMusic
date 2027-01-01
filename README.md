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
