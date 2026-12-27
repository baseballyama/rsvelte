;
function $$render() {
  const pattern=/[(){}\/]+/giu;
;

  async () => {
    {
      svelteHTML.createElement("p", {
        "class": pattern.test("a") ? "a" : "b",
      });
    }
  };
  return (/** @type {typeof __rsvelte_export_isomorphic<{ [x: string]: never }, {}, string>} */ (__rsvelte_export_isomorphic))()(__rsvelte_any_event({}), {});
}
export const Regex__SvelteComponent_ = /** @type {Awaited<ReturnType<typeof $$render>>} */ ($$render());
/** @typedef {InstanceType<typeof Regex__SvelteComponent_>} Regex__SvelteComponent_ */
export default Regex__SvelteComponent_;
