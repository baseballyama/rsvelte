;
function $$render() {
  
	function make() {}
	let color = $state('red');

;

  async () => {
    {
      svelteHTML.createElement("svelte:window", {
        "onclick": make,
      });
      __sveltets_2_ensureType(String, Number, make());
    }
    {
      svelteHTML.createElement("svelte:body", {});
      __sveltets_2_ensureType(String, Number, `a ${color} b ${make()}`);
      __sveltets_2_ensureType(String, Number, "1px");
    }
    {
      svelteHTML.createElement("svelte:document", {});
      __sveltets_2_ensureType(String, Number, color);
    }
  };
  return (/** @type {typeof __rsvelte_export_component<globalThis.Record<string, never>, {}, "">} */ (__rsvelte_export_component))();
}
export const StyleDirectiveOnASpecialElement__SvelteComponent_ = /** @type {Awaited<ReturnType<typeof $$render>>} */ ($$render());
/** @typedef {ReturnType<typeof StyleDirectiveOnASpecialElement__SvelteComponent_>} StyleDirectiveOnASpecialElement__SvelteComponent_ */
export default StyleDirectiveOnASpecialElement__SvelteComponent_;
