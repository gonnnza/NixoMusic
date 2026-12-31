# 009 — Cliente InnerTube nativo (descubrimiento YouTube Music)

**Rama**: `feature/innertube`
**Estado**: búsqueda de metadatos implementada y probada sin red.

## Qué incluye

- Cliente `nixomusic_io::innertube::Innertube` que consulta el endpoint
  `https://music.youtube.com/youtubei/v1/search` con el contexto `WEB_REMIX`,
  al estilo del módulo InnerTube de ArchiveTune.
- Parseo defensivo de `musicShelfRenderer` → `musicResponsiveListItemRenderer`:
  título, artistas, álbum, duración, video ID, carátula y URL de YouTube Music.
- El mismo comando que los demás proveedores:

```bash
nixomusic metadata search innertube "Daft Punk" --limit 8 --format json
nixomusic metadata match innertube <id-o-ruta-del-catálogo>
```

- `Innertube` implementa `RemoteMetadataProvider`, por lo que `match` reutiliza
  la validación local de título/artista/álbum/duración (±3 s).

## Límites de esta rama (intencionales)

- **No** implementa PO tokens, BotGuard, `morideobfuscator`, descifrado de
  firmas ni resolución de streams de audio.
- **No** descarga ni reproduce audio de YouTube/YouTube Music.
- La búsqueda es explícita (no se ejecuta al navegar la biblioteca).
- La versión del cliente y el idioma/región se pueden ajustar con
  `NIXOMUSIC_INNERTUBE_VERSION`, `NIXOMUSIC_INNERTUBE_HL` y
  `NIXOMUSIC_INNERTUBE_GL`.

## Pruebas

- Parseo de una respuesta mínima con la misma forma que la respuesta real de
  InnerTube (shelf + renderer + columnas fijas/flexibles).
- Parseo de duraciones `m:ss` / `h:mm:ss` y separación artista/álbum.
- El cliente HTTP no se prueba contra la red en CI.
