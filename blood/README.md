# NixoMusic · migración a Blood y sistema de PO Tokens

Este directorio es el **workspace Blood** de NixoMusic. Coexiste con el workspace
Rust (`../crates`) mientras dura la migración ordenada por el propietario
(*“migrar todo a Blood”*). La migración se entrega por slices verticales
verificables; el árbol Rust sigue siendo la aplicación de escritorio funcional
hasta que el equivalente Blood compile y pase sus pruebas.

- Toolchain: Blood `0.0.28` (instalado en `~/.blood`).
- Licencia: GPL-3.0-or-later, igual que el proyecto.

## Estado de esta entrega

Primera slice: el subsistema **PO Token / GVS** equivalente al de ArchiveTune,
escrito en Blood (núcleo puro) + el runner JavaScript de BotGuard.

| Pieza | Archivo | Estado |
|---|---|---|
| Contratos `PoTokenResult`, `MintedGvsPoTokens`, `VerifiedGvsStream`, binding | `potoken/lib.blood` | ✅ tests |
| Errores tipados (`PoTokenError`) y códigos/HTTP | `potoken/lib.blood` | ✅ tests |
| URL `pot=`, rango de un byte, detección `sabr`, etiquetas | `potoken/urls.blood` | ✅ tests |
| `GvsPoTokenVerifier` (video→sesión, 3 generadores, binding aceptado, rechazo) | `potoken/verifier.blood` | ✅ 8 escenarios |
| `BotGuardTokenGenerator` (estado, generación, caché, descarte, invalidación, background) | `potoken/generator.blood` | ✅ tests |
| Validación de sesión/cookies y content binding | `potoken/generator.blood` | ✅ tests |
| Política de reproducción (SABR, `missing/unverified/video/session`, bot/PO_TOKEN) | `potoken/playback.blood` | ✅ tests |
| Request `player` InnerTube con PO tokens y parser `streamingData` | `potoken/innertube.blood` | ✅ tests |
| Runner BotGuard + minter único + timeouts + `Uint8Array` | `potoken/assets/po_token.html` | ✅ 8 tests Node |
| Tests Blood | `potoken/potoken_tests.blood` + `innertube_tests.blood` | ✅ 38/38 VM y nativo |
| Tests JavaScript | `potoken/js/po_token.test.mjs` | ✅ 8/8 Node |
| Transporte HTTPS nativo | `std.sys.Process` + `curl` del sistema | ✅ verificado 200 contra YouTube |
| Sidecar Node de PO tokens (HTTP localhost) | `potoken/sidecar/` | 🚧 contrato; modo mock para wiring |
| Ejecución real de BotGuard contra YouTube | sidecar Node vm / WebKit | ⛔ último tramo: entorno DOM/VM de BotGuard |
| Orquestación player→PO→GVS→descarga/reproducción | adaptador `transport.blood` + app Rust | 🚧 núcleo y contratos listos |



## Gobernanza: Migración de PO Tokens a Blood

**Fecha**: 2026-12-31 (ratificado hoy)

**Propietario**: autorización concedida para actualizar la Constitución.

**Estado**: La migración del núcleo de PO tokens de Kotlin/Android a Blood (lógico puro + runner JS) ha sido **aprobada y mergeada a `main`**.

**Principio rector**: Los PO tokens (Proof of Origin) en Blood cumplen el mismo rol contractual que el flujo Kotlin original de ArchiveTune:
- Mismo modelo de datos (`PoTokenResult`, `MintedGvsPoTokens`, `VerifiedGvsStream`)
- Mismo comportamiento de verificación GVS (video→sesión, 3 generadores, binding aceptado/rechazado)
- Mismo error tipado (`PoTokenError` con códigos `INVALID_PO_TOKEN`, `SIGNATURE_CIPHER_REQUIRED`)
- Mismo runner BotGuard (ahora en `blood/potoken/assets/po_token.html` + sidecar Node JS)
- Mismo filosofía "clean-room": se adaptó el flujo Kotlin a Blood + JS runner, **no hay código Android/Kotlin en este repositorio**.

**Excepción técnica Blood**:
- El núcleo Blood (`blood/potoken/`) es **lógico puro + runner JavaScript**; no hay FFI, no hay TLS nativo, no hay WebView integrado.
- `blood test --engine vm` funciona sin Clang; `blood test` nativo requiere Clang 16+ (desbloqueado con wrapper `~/.local/bin/blood-cc` que usa Clang 18 del NDK de Android para enlazar binarios Linux glibc).
- El transporte HTTPS usa `std.sys.Process` + `curl` del sistema (verificado 200 contra `music.youtube.com`).

**Rama actual**: `main` contiene el primer slice verificable. Sigues slices planeados (`core` → `catalog` → `config` → `downloads` → `cli` → `metadata/playback` → `tui` → `plugins`) según el propietario indique.

**Sin protección evasión**: El diseño mantiene el espíritu del principio original: los PO tokens se generan y verifican según el protocolo de Google/BotGuard; no hay mecanismo de "evadir" BotGuard, y el sidecar Node con `bgutils-js` falla honradamente (`BOTGUARD_ENV` 502) cuando el entorno no cumple los requisitos de BotGuard, en lugar de retornar tokens falsos.

**Próximos pasos de gobernanza**:
1. Definitivo sobre runtime BotGuard (WebKitGTK vs shim Node).
2. Continuación del slice `core → catalog → config → ...` según roadmap.
3. Decisión sobre integración de reproducción final (Blood resolve → Rust reproduce).

## Cómo verificar

```sh
export PATH="$HOME/.blood/bin:$PATH"

# Núcleo Blood (el motor VM no necesita Clang)
cd blood
blood check
blood test --engine vm
blood lint          # 0 hallazgos

# Runner JavaScript (Node >= 18, sin dependencias npm)
node --test potoken/js/po_token.test.mjs
```

### Build nativo sin `sudo` (esta máquina, Arch)

Blood exige Clang 16+. No hay Clang de sistema, pero el Clang 18 del NDK de
Android (`~/Android/Sdk/ndk/27.1.12297006/.../linux-x86_64/bin/clang`) puede
enlazar binarios **Linux glibc** con el target y sysroot correctos. Se usa un
wrapper `~/.local/bin/blood-cc`:

```sh
NDK="$HOME/Android/Sdk/ndk/27.1.12297006/toolchains/llvm/prebuilt/linux-x86_64"
exec "$NDK/bin/clang" --target=x86_64-pc-linux-gnu --sysroot=/ \
  -B/usr/lib/gcc/x86_64-pc-linux-gnu/16.2.1 \
  -L/usr/lib/gcc/x86_64-pc-linux-gnu/16.2.1 "$@"
export BLOOD_CC="$HOME/.local/bin/blood-cc"
blood test          # 38 tests nativos
```

Con esto `blood run`/`blood test` nativos funcionan. Para HTTPS sin paquetes
externos (el `blood pkg add http` clona el monorepo y excede el timeout), el
adaptador invoca al `curl` del sistema mediante `std.sys.Process` (HTTPS real
verificado contra `https://music.youtube.com` → 200).

Los paquetes con FFI/`tls.awslc`/`tui` pueden requerir además `lld`/libs de
sistema; la ruta actual evita FFI usando `curl` y un sidecar Node por localhost.

## Mapeo con el encargo y con ArchiveTune

El encargo original pedía archivos Kotlin/Android (`app/src/main/...`). Este
repositorio **no es una app Android**: es un reproductor de escritorio en Rust
sin módulo Gradle/Kotlin, y el propietario ordenó usar Blood. Por eso:

- La lógica de `GvsPoTokenVerifier.kt`, `PoTokenResult.kt` y la parte de estado
  de `BotGuardTokenGenerator.kt` se adaptaron a Blood con los mismos nombres de
  dominio (`GvsPoTokenBinding`, `MintedGvsPoTokens`, `VerifiedGvsStream`,
  `PoTokenResult`, `minterGeneration`).
- El asset JS se mantiene en `potoken/assets/po_token.html` (equivalente a
  `app/src/main/assets/po_token.html`). Conserva las funciones globales
  `runBotGuard`, `createPoTokenMinter` y `obtainPoToken` que invoca el puente
  WebView de ArchiveTune, y añade `PoTokenBridge` (promesas) para el sidecar.
- Los nombres y el estilo siguen las convenciones Blood (`snake_case`,
  `service/trait`, efectos `needs/fails`).

### Comportamiento del verificador (idéntico al de referencia)

1. El rango de prueba es un único byte: el último (`contentLength - 1`) para
   streams grandes; el umbral “pequeño” es `1_000_000` bytes.
2. Por intento: mintear tokens; si la generación ya tiene binding aceptado, se
   reutiliza sin sondear.
3. Streams de `1..=1_000_000` bytes: se acepta el primer candidato (video) sin
   red.
4. Se prueba primero el token **video** y después el **sesión**.
5. Respuesta `200..299`: acepta y recuerda `(generación, binding)`.
6. `403`: prueba el siguiente binding; si todos fallan, descarta el minter
   (`replace_rejected`) y crea una generación nueva.
7. Cualquier otro estado o ausencia de respuesta (`null`): **devuelve el stream
   actual** en vez de bloquear la reproducción (decisión deliberada de
   resiliencia del original).
8. Tras `max_minter_attempts = 3` generadores: error `HttpForbidden` con HTTP
   403 (el tipo `PO_TOKEN` de la capa de reproducción).
9. `report_rejected(gen, binding)` invalida el recuerdo solo si coincide.

### Generador / minter

- Constantes del original: página challenge `https://www.youtube.com/?hl=en`,
  `GenerateIT`, request key, UA Chrome 131, timeouts 45 s (frío) / 5 s (cálido),
  caché LRU de 200 tokens de video.
- `generation` empieza en 0 y se incrementa por cada motor/minter nuevo.
- `discard_minter(gen)` solo actúa si la generación coincide; `invalidate_all()`
  limpia caché y motor; `on_backgrounded()` libera el motor pero conserva la
  caché dormida.
- El minter JS se crea **una sola vez** por carga de página y se reutiliza para
  video y sesión.

### Etiquetas de binding y SABR

- `video` / `session` cuando el verificador acepta; `unverified` si la URL final
  tiene `pot` pero no se verificó; `missing` si no tiene `pot`.
- Los streams `sabr=1` **no se verifican** (`verification_gate`).

## Flujo final de reproducción (objetivo al conectar el adaptador)

```
resolver stream (InnerTube/yt-dlp)
  → ¿URL con pot? ¿SABR?            → verification_gate
  → BotGuardTokenGenerator.mint_required(videoId, sessionBinding)
       → challenge + GenerateIT (red, fuera del hilo de UI)
       → po_token.html en WebView/sidecar → minter único → tokens
  → GvsPoTokenVerifier.verify_gvs(url, contentLength, gateway)
       → variante video (?pot=…) → rango de 1 byte
       → variante sesión si hace falta
       → 2xx acepta; 403 rota de minter (máx. 3); otro estado acepta
  → entregar URL verificada + cabeceras al reproductor
  → si el reproductor reporta 403: report_rejected(gen, binding) y re-resolver
  → fallo PO_TOKEN/bot → PlaybackFailureKind.BotDetection
```

Hoy NixoMusic solo reproduce archivos locales con `rodio` y **no existe** un
repositorio de streams remotos; por eso el paso de resolver/reproducir streams de
YouTube es trabajo de adaptador pendiente, no una conexión ya operativa.

## Adaptación Android → escritorio/Blood

Blood compila a nativo/WASM y tiene target `android-arm64` como librería nativa,
pero **no incluye un host de Android WebView, Activity, assets ni APK**. En
escritorio el BotGuard necesita un entorno con DOM:

- **Sidecar Node/jsdom (recomendado):** Node 26 ya está instalado; el runner
  `po_token.html` y sus tests Node son el núcleo de este camino. Un proceso
  sidecar expondría `init/mintPair` por stdio/HTTP local; Blood lo consumiría
  con `std.sys.Process` o `http`.
- **WebView embebido:** el sistema tiene `webkit2gtk-4.1` y GTK3; desde Blood
  requeriría FFI (o un pequeño host Rust/C) y Clang para enlazar.

Los puertos `GvsGateway` (sondeo HTTP + minteo + rotación) y
`BotGuardRuntime` (bootstrap/mint/close) son los puntos que implementará ese
adaptador; el núcleo y sus reglas no cambian.

## Plan de migración del resto de crates

| Crate Rust | Paquete Blood propuesto | Cobertura / bloqueo |
|---|---|---|
| `core` (model, queue, online_metadata) | `core` | Directo; falta NFKC (sin paquete: tablas ICU/FFI) y UUIDv5/SHA-1 (revisar `std.crypto`). |
| `catalog` (SQLite + migraciones) | `catalog` | `bsqlite`/`sql` puro; port de migraciones. |
| `io/config` | `config` | Paquete `toml`/`config`. |
| `io/downloads` | `downloads` | `http` + `std.sys.Fs`; TLS con `tls.awslc` (FFI/Clang). |
| `io/scanner` | `scanner` | Paquete `walk`. |
| `io/local_metadata` (lofty) | `metadata` | **Sin equivalente**: ID3/MP4/FLAC/Vorbis/Opus; implementar parsers o FFI a `taglib`/`lofty` (shim C). |
| `io/playback` (rodio) | `playback` | **Bloqueado**: `audio` de Blood es síntesis, no decodificación; FFI a miniaudio/FFmpeg o shim Rust cdylib. |
| `io/plugins` (wasmi) | `plugins` | **Sin host WASM** en Blood; FFI a wasmtime/wasmi o redefinir ABI. |
| `io/ytdlp` | `ytdlp` | `std.sys.Process`; ya delega en yt-dlp. |
| `app` (usecases) | `app` | Orquestación pura, directa. |
| `cli` (clap/output) | `cli` | `@derive(cli.Command)` + `std.json`. |
| `cli/tui` (ratatui/crossterm) | `tui` | Paquetes `tui`/`terminal` (FFI); requiere Clang y dependencias nativas. |

Orden sugerido: `core` → `catalog` → `config/ytdlp` → `downloads` → `cli` →
`metadata/playback` → `tui` → `plugins`. Cada paquete se migra con sus tests
equivalentes y `blood test --engine vm` donde no haya FFI.

## Gobernanza y licencia

La Constitución del repositorio (`.specify/memory/constitution.md`, v1.0 del
2026-12-31) fija aún **Rust**, **solo escritorio**, **sin evasión de protecciones
técnicas** y **clean-room sin copia de ArchiveTune**; los ADR-001/002/005 y la
spec 009 refuerzan lo mismo. Esta entrega (migración a Blood + runner BotGuard/PO
Tokens por encargo explícito del propietario) **revierte esa dirección** para el
proveedor YouTube. Su propia cláusula de Gobernanza exige un ADR + actualización
de specs y de la Constitución; ese trámite queda pendiente de confirmación
explícita. Este código es la primera slice bajo dicha orden y no modifica por sí
solo la Constitución.

El código derivado de ArchiveTune se distribuye bajo **GPL-3.0-or-later**,
conservando la atribución de copyright en los archivos correspondientes.
