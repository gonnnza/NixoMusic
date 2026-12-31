# 005 — Proveedores WASM aislados

**Estado**: ABI v1, instalación local, listado, búsqueda y retirada implementados.

- `plugin install ID archivo.wasm` valida el módulo y el ABI antes de copiarlo
  al directorio de datos, sin sobrescribir uno existente.
- `plugin search ID CONSULTA` ejecuta el módulo y devuelve candidatos JSON.
  Si un candidato incluye `audio_url`, se valida como URL HTTPS directa.
  No se la abre automáticamente; para abrirla el usuario debe crear una
  descarga explícita desde una fuente que permita descargar.
- `plugin list` enumera los instalados y `plugin remove ID` retira el elegido.
- Sin importaciones: nada de WASI, red, filesystem, variables de entorno,
  credenciales ni ejecución de procesos. Límite de binario 1 MiB, memoria
  16 MiB, entrada 4 KiB, salida 64 KiB y presupuesto de combustible.
- El host rechaza el módulo si el JSON o los punteros son inválidos. La
  búsqueda explícita no toca el catálogo ni sustituye las APIs oficiales.

## ABI v1

| Exportación | Contrato |
|---|---|
| `memory` | Memoria lineal WASM |
| `alloc(i32) -> i32` | Reserva espacio para la consulta en UTF-8; devuelve un offset |
| `resolve(i32, i32) -> i64` | Recibe offset y longitud. Devuelve `(offset << 32) \| longitud` de la respuesta UTF-8 |

Ejemplo de respuesta:

```json
{"candidates":[{"title":"Pista","artists":["Artista"],"album":"Álbum","duration_secs":120}]}
```

Cada invocación usa una instancia nueva. Solo `title` es obligatorio en
cada candidato. La consulta y la respuesta no persisten en el host.
