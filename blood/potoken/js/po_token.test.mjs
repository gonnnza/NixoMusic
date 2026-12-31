// Tests del runner BotGuard (po_token.html) con un entorno BotGuard simulado.
//
// No requiere red ni Android: se extrae el <script> del HTML y se ejecuta en un
// contexto vm de Node con un BotGuard falso que replica el contrato:
//   window[globalName].a(program, vmCallback, ...)
//   vmCallback(asyncSnapshot, ...)
//   asyncSnapshot(done, [contentBinding, ts, webPoSignalOutput, skip])
//   webPoSignalOutput[0] = getMinter(integrity) -> mint(identifier) -> Uint8Array
//
// Ejecutar: node --test blood/potoken/js/
import { test } from 'node:test';
import assert from 'node:assert/strict';
import vm from 'node:vm';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const here = path.dirname(fileURLToPath(import.meta.url));
const htmlPath = path.join(here, '..', 'assets', 'po_token.html');
const html = fs.readFileSync(htmlPath, 'utf8');
const match = html.match(/<script>([\s\S]*?)<\/script>/);
assert.ok(match, 'po_token.html debe contener un <script> inline');
const scriptSource = match[1];

// Intérprete falso: define el global de la VM y captura el snapshot.
const HAPPY_INTERPRETER = `
  window.__bg = {
    a: function (program, vmCallback) {
      vmCallback(
        function asyncSnapshot(done, args) {
          var webPoSignalOutput = args[2];
          webPoSignalOutput.push(function getMinter(integrityToken) {
            window.__mock.getMinterCalls++;
            // getMinter también puede ser asíncrono en el BotGuard real.
            return Promise.resolve(function mint(identifier) {
              window.__mock.mintCalls++;
              var id0 = identifier && identifier.length ? identifier[0] : 0;
              var itLen = integrityToken && integrityToken.length ? integrityToken.length : 0;
              var token = new Uint8Array(120);
              for (var i = 0; i < 120; i++) token[i] = (i + id0 + itLen) & 255;
              // El minteo puede ser síncrono o devolver una Promise.
              return Promise.resolve(token);
            });
          });
          done({ snapshot: true });
        },
        function shutdown() {},
        function passEvent() {},
        function checkCamera() {}
      );
    }
  };
`;

// VM que nunca entrega la función asíncrona (simula un arranque colgado).
const HANG_INTERPRETER = `
  window.__broken = { a: function () { /* no llama al callback */ } };
`;

// VM cuyo intérprete lanza al cargar.
const THROW_INTERPRETER = `throw new Error('interpreter boom');`;

// VM cuyo snapshot no publica la fábrica del minter.
const NO_MINTER_INTERPRETER = `
  window.__nomin = {
    a: function (program, vmCallback) {
      vmCallback(function asyncSnapshot(done) { done({}); }, function(){}, function(){}, function(){});
    }
  };
`;

function loadBridge() {
  const logs = [];
  const mock = { getMinterCalls: 0, mintCalls: 0 };
  const sandbox = {
    console: {
      log: (...a) => logs.push(a.join(' ')),
      info: (...a) => logs.push(a.join(' ')),
      warn: (...a) => logs.push('WARN ' + a.join(' ')),
      error: (...a) => logs.push('ERROR ' + a.join(' ')),
      debug: () => {}
    },
    setTimeout,
    clearTimeout,
    setInterval,
    clearInterval,
    TextEncoder,
    TextDecoder,
    __mock: mock
  };
  sandbox.window = sandbox;
  vm.createContext(sandbox);
  vm.runInContext(scriptSource, sandbox, { filename: 'po_token.html.js' });
  return { sandbox, logs, mock };
}

function challenge(interpreter, globalName = '__bg') {
  return { globalName, program: { fake: true }, interpreterJavascript: interpreter };
}

test('expone las funciones globales compatibles con el puente Kotlin', () => {
  const { sandbox } = loadBridge();
  assert.equal(typeof sandbox.runBotGuard, 'function');
  assert.equal(typeof sandbox.createPoTokenMinter, 'function');
  assert.equal(typeof sandbox.obtainPoToken, 'function');
  assert.equal(typeof sandbox.PoTokenBridge.init, 'function');
});

test('inicializa el minter una sola vez y reutiliza para video y sesión', async () => {
  const { sandbox, mock } = loadBridge();
  await sandbox.PoTokenBridge.init({
    challenge: challenge(HAPPY_INTERPRETER),
    integrityToken: 'integrity-token',
    vmWaitMs: 1000
  });
  assert.equal(mock.getMinterCalls, 1);

  const pair = await sandbox.PoTokenBridge.mintPair('videoA', 'sessionA');
  assert.equal(mock.getMinterCalls, 1, 'el minter no se recrea');
  assert.equal(mock.mintCalls, 2, 'un token de video y uno de sesión');
  assert.equal(pair.minterGeneration, 1);
  assert.ok(pair.playerToken.length >= 100, 'player token base64url largo');
  assert.ok(pair.sessionToken.length >= 100);
  assert.match(pair.playerToken, /^[A-Za-z0-9_-]+$/);

  await sandbox.PoTokenBridge.mintPair('videoB', 'sessionB');
  assert.equal(mock.getMinterCalls, 1, 'sigue siendo el mismo minter');
  assert.equal(mock.mintCalls, 4);

  // init adicional no recrea nada.
  const again = await sandbox.PoTokenBridge.init({
    challenge: challenge(HAPPY_INTERPRETER),
    integrityToken: 'integrity-token'
  });
  assert.equal(again.reused, true);
  assert.equal(mock.getMinterCalls, 1);
});

test('mint antes de init falla con MNT:NotInit', async () => {
  const { sandbox } = loadBridge();
  await assert.rejects(sandbox.PoTokenBridge.mintBytes('video'), /MNT:NotInit/);
});

test('rechaza un resultado que no es Uint8Array con ODM:Invalid', async () => {
  const { sandbox } = loadBridge();
  await sandbox.PoTokenBridge.init({
    challenge: challenge(HAPPY_INTERPRETER),
    integrityToken: 'it',
    vmWaitMs: 1000
  });
  sandbox.PoTokenBridge._setMinterForTest(() => [1, 2, 3]);
  await assert.rejects(sandbox.PoTokenBridge.mintBytes('video'), /ODM:Invalid/);
});

test('timeout si el VM no entrega la función asíncrona', async () => {
  const { sandbox } = loadBridge();
  await assert.rejects(
    sandbox.PoTokenBridge.init({
      challenge: challenge(HANG_INTERPRETER, '__broken'),
      integrityToken: 'it',
      vmWaitMs: 20
    }),
    /VM:Timeout/
  );
});

test('error tipado si el intérprete BotGuard falla al cargar', async () => {
  const { sandbox } = loadBridge();
  await assert.rejects(
    sandbox.PoTokenBridge.init({
      challenge: challenge(THROW_INTERPRETER),
      integrityToken: 'it'
    }),
    /BG:Interpreter|boom/
  );
});

test('error si el snapshot no publica la fábrica del minter', async () => {
  const { sandbox } = loadBridge();
  await assert.rejects(
    sandbox.PoTokenBridge.init({
      challenge: challenge(NO_MINTER_INTERPRETER, '__nomin'),
      integrityToken: 'it',
      vmWaitMs: 1000
    }),
    /PMD:Undefined/
  );
});

test('helpers de bytes/base64 y detección Uint8Array cross-realm', () => {
  const { sandbox } = loadBridge();
  const internals = sandbox.PoTokenInternals;
  // Uint8Array del realm de Node: la validación también usa Object#toString.
  assert.equal(internals.isUint8Array(new Uint8Array(2)), true);
  assert.equal(internals.isUint8Array([1, 2]), false);
  const b64 = internals.bytesToBase64(new Uint8Array([72, 105]), false);
  assert.equal(b64, 'SGk=');
  const b64url = internals.bytesToBase64(new Uint8Array([251, 255]), true);
  assert.match(b64url, /^[A-Za-z0-9_-]+$/);
});
