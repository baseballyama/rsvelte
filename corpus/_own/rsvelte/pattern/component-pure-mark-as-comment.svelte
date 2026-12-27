<script>
	import { h } from "./h.js";

	const dropped = /* @__PURE__ */ h();

	function local() {
		return /* @__PURE__ */ h();
	}

	const kept = /* @__PURE__ */ local();
</script>

<p>{dropped}{kept}</p>
