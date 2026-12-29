import "svelte/internal/init-operations";
import "svelte/internal/disclose-version";
import * as $ from "svelte/internal/client";
var root = $.from_html(`<p>hi</p>`);
export default function A($$anchor) {
	var p = root();
	$.append($$anchor, p);
}
