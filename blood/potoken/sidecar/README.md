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
2. **`bgutils-js`** (recomendado en la práctica): instalar `bgutils-js` en esta
   carpeta (`npm i bgutils-js`) y usarlo dentro de `botguard_provider.mjs`.
   Sigue siendo un sidecar Node; solo se delega el entorno de BotGuard.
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
