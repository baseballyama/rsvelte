import { load } from './data.js';

export class Feed {
	items = $state([]);
	latest = $derived(this.items.length);

	async read() {
		for await (const item of load('stream')) this.items.push(item);
		this.items = [await load('a'), await load('b')];
	}
}

export async function read() {
	const value = $derived(await load(1));
	// svelte-ignore await_reactivity_loss
	for await (const part of load('stream')) await part;
	return value;
}
