import * as $ from "svelte/internal/server";
const data = { n: 0 };
const state = { data };
export default function Store_rune_module($$renderer) {
	$$renderer.push(`<p>${$.escape(state.data.n)}</p>`);
}
