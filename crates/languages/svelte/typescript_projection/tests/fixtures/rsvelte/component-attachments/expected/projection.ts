;
import C from './C.svelte';
;

;

function $$render() {
  
		let x = $state(1);
	let /** @typedef {{ D: any }} $$ComponentProps *//** @type {$$ComponentProps} */ { D } = $props();
	const a = (n) => {};

;

  async () => {
    {
      new (__rsvelte_component(C))({
        target: __rsvelte_target(),
        props: {
          [Symbol("@attach")]: a,
        },
      });
    }
    {
      new (__rsvelte_component(C))({
        target: __rsvelte_target(),
        props: {
          "a": 1,
          [Symbol("@attach")]: (n) => console.log(n, x),
          "b": x,
          [Symbol("@attach")]: a,
        },
      });
    }
    {
      new (__rsvelte_component(D))({
        target: __rsvelte_target(),
        props: {
          children: __rsvelte_children,
          [Symbol("@attach")]: a,
        },
      });
      D;
    }
    {
      new (__rsvelte_component(D))({
        target: __rsvelte_target(),
        props: {
          [Symbol("@attach")]: a,
        },
      });
    }
    if (x) {
      {
        new (__rsvelte_component(C))({
          target: __rsvelte_target(),
          props: {
            ...({ y: 1 }),
            [Symbol("@attach")]: a,
          },
        });
      }
    }
    {
      svelteHTML.createElement("button", {
        "onclick": () => x++,
      });
    }
    {
      new (__rsvelte_component(C))({
        target: __rsvelte_target(),
        props: {
          [Symbol("@attach")]: x > 1 ? a : null,
          [Symbol("@attach")]: (n) => a(n, x),
        },
      });
    }
  };
  return (/** @type {typeof __rsvelte_export_component<$$ComponentProps, {}, "">} */ (__rsvelte_export_component))();
}
export const ComponentAttachments__SvelteComponent_ = /** @type {__rsvelte_javascript_export<Awaited<ReturnType<typeof $$render>>>} */ ($$render());
/** @typedef {ReturnType<typeof ComponentAttachments__SvelteComponent_>} ComponentAttachments__SvelteComponent_ */
export default ComponentAttachments__SvelteComponent_;
