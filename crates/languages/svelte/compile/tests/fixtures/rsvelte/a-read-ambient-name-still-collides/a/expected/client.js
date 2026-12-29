import "svelte/internal/init-operations";
import "svelte/internal/disclose-version";
import * as $ from "svelte/internal/client";
var root = $.from_html(`<p></p>`);
export default function A_1($$anchor) {
	var p = root();
	p.textContent = typeof A;
	$.append($$anchor, p);
}
