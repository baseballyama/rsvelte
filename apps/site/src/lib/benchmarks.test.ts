import assert from 'node:assert/strict';
import { test } from 'node:test';
import { duration, memory, speed } from './benchmarks.ts';

function compare(other: number, rsvelte: number): string {
	return speed({
		tool: '',
		other: { seconds: other, megabytes: 1 },
		rsvelte: { seconds: rsvelte, megabytes: 1 },
	});
}

test('a speed has two significant digits', () => {
	assert.equal(compare(24.49, 0.089), '280×');
	assert.equal(compare(1.12, 0.058), '19×');
	assert.equal(compare(9.11, 3.05), '3.0×');
});

test('a time and a size have the unit that suits them', () => {
	assert.equal(duration(0.015), '15 ms');
	assert.equal(duration(4.9), '4.90 s');
	assert.equal(memory(886), '886 MB');
	assert.equal(memory(2180), '2.18 GB');
});
