import assert from 'node:assert/strict';
import { test } from 'node:test';
import { retrying } from './retry.ts';

/** A `fetch` that answers with each of `outcomes` in turn: a status, or a failed connection. */
function server(...outcomes: (number | Error)[]) {
	const left = [...outcomes];
	const request = async () => {
		const outcome = left.shift();
		if (outcome === undefined) throw new Error('one request too many');
		if (outcome instanceof Error) throw outcome;
		return new Response(null, { status: outcome });
	};
	return { request: retrying(request, [0, 0]), left };
}

test('a request is repeated while the server or the connection fails', async () => {
	const { request, left } = server(503, new TypeError('Failed to fetch'), 200);
	assert.equal((await request('/a.wasm')).status, 200);
	assert.deepEqual(left, []);
});

test('a file that does not exist is not requested again', async () => {
	const { request, left } = server(404, 200);
	assert.equal((await request('/a.wasm')).status, 404);
	assert.deepEqual(left, [200]);
});

test('the last failure reaches the caller', async () => {
	assert.equal((await server(503, 503, 503).request('/a.wasm')).status, 503);
	const lost = new TypeError('Failed to fetch');
	await assert.rejects(server(503, 503, lost).request('/a.wasm'), lost);
});
