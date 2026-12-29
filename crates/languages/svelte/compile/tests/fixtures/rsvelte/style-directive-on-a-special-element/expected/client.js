import "svelte/internal/init-operations";
import "svelte/internal/disclose-version";
import * as $ from "svelte/internal/client";
export default function Style_directive_on_a_special_element($$anchor) {
	function make() {}
	let color = "red";
	$.event("click", $.window, make);
	make();
	color;
	make();
}
