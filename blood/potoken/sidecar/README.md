# NixoMusic · PO Token sidecar

Servidor HTTP **sin dependencias npm** que expone los PO tokens al cliente
InnerTube escrito en Blood. Mantiene la semántica del minter único y la
rotación por generación.

```sh
# Solo para pruebas de cableado local (tokens de relleno; no válidos en YouTube)
PO_PROVIDER=mock PO_SIDECAR_PORT=8787 node po_token_server.mjs

# Modo real (necesita un provider BotGuard; ver más abajo)
PO_PROVIDER=botguard node po_token_server.mjs
```

## Contrato

| Método | Ruta | Respuesta |
|---|---|---|
| GET | `/health` | `{ ok, mode, generation }` |
| GET | `/token?video=<id>&session=<binding>` | `{ playerToken, sessionToken, minterGeneration }` |
| POST | `/discard?generation=<n>` | `{ ok, generation }` |
| GET | `/generation` | `{ generation }` |

El cliente Blood llama a estos endpoints por `http://127.0.0.1:8787` usando
`curl` desde `std.sys.Process` (sin cliente HTTP nativo adicional).

## Provider BotGuard real

`po_token_server.mjs` carga `botguard_provider.mjs` si existe. Ese módulo debe
exportar `createBotGuardProvider({ htmlUrl })` con:

```js
export async function createBotGuardProvider({ htmlUrl }) {
  // 1. GET https://www.youtube.com/?hl=en y extraer el challenge (interpreterUrl, program, globalName)
  // 2. GET del interpreterUrl (VM JS)
  // 3. Ejecutar po_token.html (runBotGuard) en un entorno VM/DOM
  // 4. POST https://www.youtube.com/api/jnn/v1/GenerateIT con [REQUEST_KEY, botguardResponse]
  // 5. createPoTokenMinter(webPoSignalOutput, integrityToken) UNA vez
  // 6. token(videoId, sessionId) -> { playerToken, sessionToken, minterGeneration }
  // 7. discard(generation)
  return { token, discard, generation };
}
```

Opciones de entorno para el paso 3 (la parte sensible, porque BotGuard espera
un entorno de navegador):

1. **Shim VM zero-dep** (mejor esfuerzo): `node:vm` + `window/navigator/document`
   mínimos. Frágil ante cambios de BotGuard.
2. **`bgutils-js`** (integrado en `botguard_provider.mjs`): dependencia npm
   declarada en `package.json`; el servidor la carga en modo `botguard`.
   ⚠️ **Hallazgo verificado en esta máquina (2026-12-31):** con un shim mínimo
   de `window/navigator/document`, `getChallenge` + el VM + `GenerateIT`
   funcionan (HTTP 200), pero BotGuard **no expone `webPoSignalOutput[0]`**
   (la fábrica del minter) porque el entorno Node no cumple sus comprobaciones.
   El provider lanza `BOTGUARD_ENV` (HTTP 502) de forma explícita. Para tokens
   reales hace falta la opción 3 (motor real) o un entorno de navegador
   completo (p. ej. el `env` de bgutils-ytdlp-pot-provider).
3. **Host WebKitGTK**: un pequeño launcher C con `webkit2gtk-4.1` (ya instalado
   en la máquina) que cargue `../assets/po_token.html` con origen
   `https://www.youtube.com` y haga los `fetch` same-origin. Es el motor real
   más fiel a un WebView.

Sin provider real, `/token` en modo `botguard` responde **501** con
instrucciones; no hay fallback silencioso a tokens mock.

## Tests

```sh
node --test blood/potoken/sidecar/po_token_server.test.mjs
```

## Proveedor definitivo: Host WebKitGTK en C

El host `webkit_gtk_host.c` (en `blood/potoken/sidecar/`) es el proveedor
definitivo para BotGuard que evita las restricciones de entorno Node:

**Compilar**:
```bash
gcc -o webkit_gtk_host webkit_gtk_host.c $(pkg-config --cflags --libs webkit2gtk-4.1)
```

**Ejecutar**:
```bash
./webkit_gtk_host
```
Carga `../assets/po_token.html` con contexto YouTube, ejecuta el VM de BotGuard
y captura el minter+tokens generados.

**Integración con el sidecar**:
El sidecar `po_token_server.mjs` soporta modo `webkitgtk` (actualmente indica 501
por implementarse, pero la infraestructura está lista). Para usarlo:

```bash
PO_PROVIDER=webkitgtk PO_SIDECAR_PORT=8787 node po_token_server.mjs
```

**Ventajas**:
- Motor de navegador real (WebKit2GTK 4.1, instalado en la máquina)
- Cumple todas las comprobaciones de BotGuard (no retiene webPoSignalOutput)
- Tokens potencialmente válidos para YouTube

**Desventajas**:
- Requiere compilación C + enlazar contra webkit2gtk
- Proceso separado que el sidecard Node debe orquestar
- Wrapper JS↔C para intercambio de tokens aún en prototipo

**Ruta recomendada**: Si se necesitan tokens reales de YouTube y no conformarse con
modo mock, esta es la vía de menor resistencia frente a escribir un entorno DOM
completo en Node o depender de bgutils-js en entornos que no cumplen sus cheques.
