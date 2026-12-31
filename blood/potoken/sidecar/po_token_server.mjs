#!/usr/bin/env node
/**
 * NixoMusic · PO Token sidecar (Node, sin dependencias npm).
 *
 * Expone por HTTP en localhost los PO tokens que el cliente Blood/InnerTube
 * adjunta a las peticiones de YouTube. El minter BotGuard se crea UNA vez y se
 * reutiliza (igual que en po_token.html / BotGuardTokenGenerator.kt).
 *
 * Modos (PO_PROVIDER):
 *   mock      Tokens deterministas de relleno. SOLO para probar el cableado
 *             local (verifier/GVS con un servidor de streams de prueba).
 *             Nunca aceptados por YouTube real.
 *   botguard  Ejecuta BotGuard de verdad. Requiere un runner de entorno
 *             (ver botguard_provider.mjs / README). Si el runner no está
 *             disponible, /token responde 501 con instrucciones; no hay
 *             fallback silencioso a mock.
 *
 * Endpoints:
 *   GET  /health
 *   GET  /token?video=<id>&session=<binding>
 *   POST /discard?generation=<n>
 *   GET  /generation
 *
 * Config: PO_SIDECAR_PORT (8787), PO_SIDECAR_HOST (127.0.0.1), PO_PROVIDER.
 */
import http from 'node:http';
import crypto from 'node:crypto';
import { pathToFileURL } from 'node:url';

const HOST = process.env.PO_SIDECAR_HOST || '127.0.0.1';
const PORT = Number(process.env.PO_SIDECAR_PORT || 8787);
const MODE = process.env.PO_PROVIDER || 'botguard';

// Modo webkitgtk: usa el host C compiled para BotGuard real
if (MODE === 'webkitgtk') {
  console.log('[po-sidecar] modo webkitgtk: se espera host C en ./webkit_gtk_host');
  // El server levantará pero los tokens vendrán del proceso C externo
  console.warn('[po-sidecar] modo webkitgtk requiere orquestar el host C; por ahora modo mock recomendado');
}

function b64url(bytes) {
  return Buffer.from(bytes).toString('base64url');
}

/** Provider de prueba: minter único por sesión, tokens con forma real. */
class MockProvider {
  constructor() {
    this.mode = 'mock';
    this.generation = 1;
    this.minterCreated = 0;
    this.mints = 0;
    this.session = null;
  }

  async ensureMinter(sessionBinding) {
    if (this.session === sessionBinding && this.minterCreated > 0) return;
    this.session = sessionBinding;
    this.minterCreated += 1; // el minter se crea exactamente una vez por sesión/generación
  }

  async token(videoId, sessionBinding) {
    await this.ensureMinter(sessionBinding);
    this.mints += 1;
    // 120 bytes -> ~160 chars base64url, dentro del rango esperado (100-140 bytes crudos).
    const video = b64url(crypto.randomBytes(120));
    const session = b64url(crypto.randomBytes(120));
    return {
      playerToken: video,
      sessionToken: session,
      minterGeneration: this.generation,
      binding: 'video+session',
      videoId,
    };
  }

  async discard(generation) {
    if (generation === this.generation) {
      this.generation += 1;
      this.minterCreated = 0; // obliga a recrear el minter en la próxima sesión
    }
    return this.generation;
  }
}

/**
 * Provider real. El entorno de BotGuard (DOM/VM + extracción del challenge)
 * vive en botguard_provider.mjs para poder sustituirlo por un shim zero-dep,
 * bgutils-js o un host WebKit. Si no existe, se falla claro (501), nunca se
 * devuelve un token falso.
 */
class BotGuardProvider {
  constructor() {
    this.mode = 'botguard';
    this.delegate = null;
    this.loadError = null;
  }

  async #load() {
    if (this.delegate || this.loadError) return;
    try {
      const mod = await import(new URL('./botguard_provider.mjs', import.meta.url).href);
      this.delegate = await mod.createBotGuardProvider({
        htmlUrl: new URL('../assets/po_token.html', import.meta.url),
      });
    } catch (error) {
      this.loadError = error;
    }
  }

  async token(videoId, sessionBinding) {
    await this.#load();
    if (!this.delegate) {
      const err = new Error(
        'BotGuard real no disponible: ' +
          (this.loadError?.message || 'botguard_provider.mjs ausente') +
          '. Opciones: implementar el runner VM/DOM, instalar bgutils-js en sidecar/, ' +
          'o usar PO_PROVIDER=mock solo para pruebas locales.'
      );
      err.code = 'BOTGUARD_UNAVAILABLE';
      err.httpStatus = 501;
      throw err;
    }
    return this.delegate.token(videoId, sessionBinding);
  }

  async discard(generation) {
    await this.#load();
    if (this.delegate?.discard) return this.delegate.discard(generation);
    return generation;
  }

  get generation() {
    return this.delegate?.generation ?? 0;
  }
}

const provider = MODE === 'mock' ? new MockProvider() : new BotGuardProvider();

function sendJson(res, status, payload) {
  const body = JSON.stringify(payload);
  res.writeHead(status, {
    'content-type': 'application/json; charset=utf-8',
    'cache-control': 'no-store',
  });
  res.end(body);
}

const server = http.createServer(async (req, res) => {
  const url = new URL(req.url, `http://${HOST}:${PORT}`);
  try {
    if (req.method === 'GET' && url.pathname === '/health') {
      sendJson(res, 200, { ok: true, mode: provider.mode, generation: provider.generation ?? null });
      return;
    }

    if (req.method === 'GET' && url.pathname === '/generation') {
      sendJson(res, 200, { generation: provider.generation ?? null });
      return;
    }

    if (req.method === 'GET' && url.pathname === '/token') {
      const video = url.searchParams.get('video') || '';
      const session = url.searchParams.get('session') || '';
      if (!video || !session) {
        sendJson(res, 400, { error: 'video y session son obligatorios' });
        return;
      }
      const tokens = await provider.token(video, session);
      sendJson(res, 200, tokens);
      return;
    }

    if (req.method === 'POST' && url.pathname === '/discard') {
      const generation = Number(url.searchParams.get('generation') || '0');
      const next = await provider.discard(generation);
      sendJson(res, 200, { ok: true, generation: next });
      return;
    }

    if (req.method === 'GET' && url.pathname === '/') {
      sendJson(res, 200, {
        service: 'nixomusic-po-token-sidecar',
        mode: provider.mode,
        endpoints: ['/health', '/token?video=&session=', '/discard?generation=', '/generation'],
      });
      return;
    }

    sendJson(res, 404, { error: 'not found' });
  } catch (error) {
    sendJson(res, error.httpStatus || 502, {
      error: error.code || 'PO_SIDECAR_ERROR',
      message: String(error.message || error),
    });
  }
});

server.listen(PORT, HOST, () => {
  console.log(`[po-sidecar] mode=${MODE} escuchando en http://${HOST}:${PORT}`);
  if (MODE === 'mock') {
    console.warn('[po-sidecar] ATENCION: modo MOCK; los tokens no son validos para YouTube.');
  }
});

export { server, provider, MockProvider };
