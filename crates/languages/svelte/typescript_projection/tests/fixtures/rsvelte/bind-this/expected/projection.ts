;
import Foo from './Foo.svelte';;

;

function $$render() {
  
	
	let /** @typedef {{ p?: any, C: any }} $$ComponentProps *//** @type {$$ComponentProps} */ { p = $bindable(), C } = $props();
  p;

	let el;
	let a = $state();
	let refs = $state([]);
	let items = $state([{ el: null }]);
	const obj = { x: null };

;

  async () => {
    {
      el = svelteHTML.createElement("div", {});
    }
    {
      a = svelteHTML.createElement("span", {});
    }
    {
      p = svelteHTML.createElement("p", {});
    }
    {
      obj.x = svelteHTML.createElement("b", {});
    }
    {
      for (let item of __rsvelte_each(items)) {
        let i = 1;
        {
          refs[i] = svelteHTML.createElement("i", {});
        }
        {
          item.el = svelteHTML.createElement("u", {});
        }
      }
    }
    {
      const __rsvelte_element0 = svelteHTML.createElement("canvas", {});
      ((v) => (el = v))(__rsvelte_element0);
    }
    {
      a = new (__rsvelte_bind_this(__rsvelte_component(Foo)))({
        target: __sveltets_2_any(),
        props: {
          "x": 1,
        },
      });
    }
    {
      a = new (__rsvelte_bind_this(__rsvelte_component(C)))({
        target: __sveltets_2_any(),
        props: {},
      });
    }
    {
      for (let n of __rsvelte_each([1, 2])) {
        let i = 1;
        (n);
        {
          refs[i] = new (__rsvelte_bind_this(__rsvelte_component(Foo)))({
            target: __sveltets_2_any(),
            props: {},
          });
        }
      }
    }
  };
  return (/** @type {typeof __rsvelte_export_component<$$ComponentProps, {}, "p">} */ (__rsvelte_export_component))();
}
export const BindThis__SvelteComponent_ = /** @type {__rsvelte_javascript_export<Awaited<ReturnType<typeof $$render>>>} */ ($$render());
/** @typedef {ReturnType<typeof BindThis__SvelteComponent_>} BindThis__SvelteComponent_ */
export default BindThis__SvelteComponent_;
