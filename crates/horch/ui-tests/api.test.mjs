import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createApi } from '../ui/api.js';

const unlockReply = async () => ({ ok: true, status: 200, statusText: 'OK', text: async () => '{"token":"fresh"}' });

test('a page with no token cannot write', () => {
  assert.equal(createApi({ fetch: unlockReply }).canWrite(), false);
});

test('a page with a token can write', () => {
  assert.equal(createApi({ fetch: unlockReply, token: 't' }).canWrite(), true);
});

test('a page can write after a key unlocks it', async () => {
  const api = createApi({ fetch: unlockReply });
  await api.unlock('k1');
  assert.equal(api.canWrite(), true);
});
