/**
 * Provider BotGuard real para el sidecar usando `bgutils-js`.
 *
 * Implementa el flujo documentado por bgutils-js:
 *   WAA Create (challenge) -> interpreter -> BotGuardClient.snapshot con
 *   webPoSignalOutput -> GenerateIT (integrity) -> WebPoMinter -> mint.
 *
 * IMPORTANTE (entorno): bgutils-js NO evita BotGuard; necesita un runtime con
 * aspecto de navegador. Este módulo instala un shim mínimo. En Node "pelado"
 * BotGuard puede ejecutar el snapshot y GenerateIT pero RETENER la fábrica del
 * minter (`webPoSignalOutput` vacío). En ese caso se lanza BOTGUARD_ENV con una
 * acción clara: usar el host WebKitGTK (motor real) o un entorno de navegador
 * completo. El servidor convierte eso en 502; nunca se devuelve un token falso.
 */

const REQUEST_KEY = process.env.PO_REQUEST_KEY || 'O43z0dpjhgX20SCx4KAo';
const WAA_KEY = 'AIzaSyDyT5W0Jh49F30Pqqtyfdf7pDLFKLJoAnw';
const UA =
  'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36';

function installBrowserShim() {
  const g = globalThis;
  const set = (name, value) => {
    try {
      g[name] = value;
    } catch {
      Object.defineProperty(g, name, { value, configurable: true, writable: true });
    }
  };
  if (!g.window) set('window', g);
  if (!g.self) set('self', g);
  set('navigator', {
    userAgent: UA,
    appVersion: '5.0 (Windows NT 10.0; Win64; x64)',
    platform: 'Win32',
    language: 'en-US',
    languages: ['en-US', 'en'],
    hardwareConcurrency: 8,
    deviceMemory: 8,
    plugins: { length: 0 },
    webdriver: false,
    maxTouchPoints: 0,
    permissions: { query: async () => ({ state: 'prompt' }) },
    sendBeacon: () => true,
    connection: { effectiveType: '4g', rtt: 50, downlink: 10 },
  });
  set('location', {
    href: 'https://www.youtube.com/?hl=en',
    origin: 'https://www.youtube.com',
    protocol: 'https:',
    host: 'www.youtube.com',
    hostname: 'www.youtube.com',
    pathname: '/',
    search: '?hl=en',
    hash: '',
  });
  const noop = () => {};
  const ctx2d = new Proxy(
    {},
    {
      get: (_t, p) => {
        if (p === 'measureText') return () => ({ width: 10 });
        if (p === 'getImageData') return () => ({ data: new Uint8ClampedArray(4) });
        return typeof p === 'string' ? noop : undefined;
      },
      set: () => true,
    }
  );
  const makeEl = (tag) => ({
    tagName: String(tag).toUpperCase(),
    nodeName: String(tag).toUpperCase(),
    style: {},
    dataset: {},
    setAttribute: noop,
    getAttribute: () => null,
    removeAttribute: noop,
    appendChild(c) {
      return c;
    },
    removeChild(c) {
      return c;
    },
    addEventListener: noop,
    removeEventListener: noop,
    getContext: () => ctx2d,
    toDataURL: () => 'data:image/png;base64,',
    getBoundingClientRect: () => ({ x: 0, y: 0, width: 10, height: 10 }),
    focus: noop,
    click: noop,
    contains: () => false,
  });
  set('document', {
    cookie: '',
    title: 'YouTube',
    characterSet: 'UTF-8',
    readyState: 'complete',
    documentElement: { style: {}, lang: 'en', clientWidth: 1920, clientHeight: 1080 },
    head: makeEl('head'),
    body: makeEl('body'),
    createElement: (t) => makeEl(t),
    createElementNS: (_ns, t) => makeEl(t),
    getElementById: () => null,
    getElementsByTagName: () => [],
    getElementsByClassName: () => [],
    querySelector: () => null,
    querySelectorAll: () => [],
    addEventListener: noop,
    removeEventListener: noop,
    hidden: false,
    visibilityState: 'visible',
    hasFocus: () => true,
  });
  set('screen', { width: 1920, height: 1080, availWidth: 1920, availHeight: 1040, colorDepth: 24, pixelDepth: 24 });
  set('history', { length: 1, pushState: noop, replaceState: noop });
  set('chrome', { runtime: {}, app: {} });
  set('devicePixelRatio', 1);
  set('innerWidth', 1920);
  set('innerHeight', 1080);
  set('outerWidth', 1920);
  set('outerHeight', 1080);
  set('pageXOffset', 0);
  set('pageYOffset', 0);
  set('scrollTo', noop);
  set('alert', noop);
  set('matchMedia', () => ({ matches: false, addListener: noop, removeListener: noop, addEventListener: noop }));
  set('getComputedStyle', () => new Proxy({}, { get: () => '' }));
  class Obs {
    observe() {}
    unobserve() {}
    disconnect() {}
    takeRecords() {
      return [];
    }
  }
  set('MutationObserver', Obs);
  set('IntersectionObserver', Obs);
  set('ResizeObserver', Obs);
  set('CustomEvent', class { constructor(n, o) { this.type = n; Object.assign(this, o); } });
  set('Event', class { constructor(n) { this.type = n; } });
  set('HTMLElement', class {});
  set('Element', class {});
  set('Node', class {});
  set('customElements', { define: noop, get: () => undefined });
  set('requestAnimationFrame', (cb) => setTimeout(() => cb(Date.now()), 0));
  set('cancelAnimationFrame', (id) => clearTimeout(id));
}

async function getIntegrityToken(botguardResponse) {
  const res = await fetch(
    'https://jnn-pa.googleapis.com/$rpc/google.internal.waa.v1.Waa/GenerateIT',
    {
      method: 'POST',
      headers: {
        'Content-Type': 'application/json+protobuf',
        'x-goog-api-key': WAA_KEY,
        'x-user-agent': 'grpc-web-javascript/0.1',
      },
      body: JSON.stringify([REQUEST_KEY, botguardResponse]),
    }
  );
  const json = await res.json();
  if (!Array.isArray(json)) throw new Error('GenerateIT respondió algo inesperado');
  // Formas observadas: [token, ttl, threshold, fallback] o [null, ttl, null, websafeFallback].
  const integrityToken = json[0] ?? json[3];
  return {
    integrityToken,
    estimatedTtlSecs: json[1] ?? 43200,
    mintRefreshThreshold: json[2] ?? 0,
    websafeFallbackToken: json[3],
  };
}

export async function createBotGuardProvider() {
  installBrowserShim();
  const { getChallenge, BotGuardClient } = await import('bgutils-js/botguard');
  const { WebPoMinter } = await import('bgutils-js/webpo');

  let minter = null;
  let generation = 1;
  let sessionBinding = null;

  async function ensureMinter(binding) {
    if (minter && sessionBinding === binding) return;
    sessionBinding = binding;

    const challenge = await getChallenge({ requestKey: REQUEST_KEY, fetchFunction: fetch });
    let interpreter =
      challenge.interpreterJavascript?.privateDoNotAccessOrElseSafeScriptWrappedValue;
    if (!interpreter && challenge.interpreterUrl) {
      const raw =
        challenge.interpreterUrl.privateDoNotAccessOrElseTrustedResourceUrlWrappedValue;
      const url = raw.startsWith('//') ? `https:${raw}` : raw;
      interpreter = await (await fetch(url)).text();
    }
    if (!interpreter) throw new Error('BG:NoInterpreter');
    // El script del intérprete define el global de la VM en este realm.
    new Function(interpreter)();

    const botguard = await BotGuardClient.create({
      program: challenge.program,
      globalName: challenge.globalName,
      globalObject: globalThis,
    });
    const webPoSignalOutput = [];
    const botguardResponse = await botguard.snapshot({ webPoSignalOutput });

    if (!webPoSignalOutput[0]) {
      const err = new Error(
        'BOTGUARD_ENV: el entorno Node no expuso la fábrica del minter (webPoSignalOutput vacío). ' +
          'Usa el host WebKitGTK (motor de navegador real) o un entorno de navegador completo.'
      );
      err.code = 'BOTGUARD_ENV';
      err.httpStatus = 502;
      throw err;
    }

    const integrity = await getIntegrityToken(botguardResponse);
    if (!integrity.integrityToken) throw new Error('GenerateIT no devolvió integrity token');
    minter = await WebPoMinter.create(integrity, webPoSignalOutput);
    generation += 0; // la generación lógica la gestiona discard
  }

  return {
    mode: 'botguard-bgutils',
    get generation() {
      return generation;
    },
    async token(videoId, session) {
      await ensureMinter(session);
      const [playerToken, sessionToken] = await Promise.all([
        minter.mintAsWebsafeString(videoId),
        minter.mintAsWebsafeString(session),
      ]);
      return { playerToken, sessionToken, minterGeneration: generation };
    },
    async discard(rejectedGeneration) {
      if (rejectedGeneration === generation) {
        minter = null;
        generation += 1;
      }
      return generation;
    },
  };
}
