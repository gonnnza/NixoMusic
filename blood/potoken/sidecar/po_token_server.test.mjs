// Test black-box del sidecar: arranca el servidor real como proceso hijo en
// modo mock y comprueba el contrato HTTP y la rotación de generación.
import { test, before, after } from 'node:test';
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import path from 'node:path';

const here = path.dirname(fileURLToPath(import.meta.url));
const PORT = 8791;
const BASE = `http://127.0.0.1:${PORT}`;

let child;

async function waitForHealth(retries = 50) {
  for (let i = 0; i < retries; i++) {
    try {
      const res = await fetch(`${BASE}/health`);
      if (res.ok) return;
    } catch {
      /* aún no arranca */
    }
    await new Promise((r) => setTimeout(r, 100));
  }
  throw new Error('el sidecar no arrancó a tiempo');
}

before(async () => {
  child = spawn(process.execPath, [path.join(here, 'po_token_server.mjs')], {
    env: { ...process.env, PO_PROVIDER: 'mock', PO_SIDECAR_PORT: String(PORT) },
    stdio: ['ignore', 'pipe', 'pipe'],
  });
  child.stderr.on('data', () => {});
  await waitForHealth();
});

after(() => {
  child?.kill('SIGTERM');
});

test('health reporta modo mock', async () => {
  const res = await fetch(`${BASE}/health`);
  assert.equal(res.status, 200);
  const body = await res.json();
  assert.equal(body.ok, true);
  assert.equal(body.mode, 'mock');
});

test('/token devuelve player+session ligados y generación', async () => {
  const res = await fetch(`${BASE}/token?video=videoA&session=sessionA`);
  assert.equal(res.status, 200);
  const token = await res.json();
  assert.equal(token.minterGeneration, 1);
  assert.ok(token.playerToken.length >= 100);
  assert.ok(token.sessionToken.length >= 100);
  assert.match(token.playerToken, /^[A-Za-z0-9_-]+$/);
});

test('discard rota la generación y los nuevos tokens la usan', async () => {
  const discard = await fetch(`${BASE}/discard?generation=1`, { method: 'POST' });
  assert.equal(discard.status, 200);
  const discarded = await discard.json();
  assert.equal(discarded.generation, 2);

  const res = await fetch(`${BASE}/token?video=videoB&session=sessionA`);
  const token = await res.json();
  assert.equal(token.minterGeneration, 2);
});

test('/token exige video y session', async () => {
  const res = await fetch(`${BASE}/token?video=solo`);
  assert.equal(res.status, 400);
});

test('ruta desconocida da 404', async () => {
  const res = await fetch(`${BASE}/nope`);
  assert.equal(res.status, 404);
});
