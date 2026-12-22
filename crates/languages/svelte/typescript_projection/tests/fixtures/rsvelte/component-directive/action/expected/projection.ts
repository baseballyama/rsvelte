;
import Comp from './Comp.svelte';
;

;

function $$render() {
  
		function a(node: Element, p: number) {}

;

  async () => {
    {
      const __rsvelte_action0 = __sveltets_2_ensureAction(a(__rsvelte_any_node, ('s')));
      new (__rsvelte_component(Comp))({
        target: __rsvelte_target(),
        props: {
          children: __rsvelte_children,
        },
      });
      Comp;
    }
  };
  return __rsvelte_export_isomorphic<globalThis.Record<string, never>, {}, string>()(__rsvelte_any_event({}), {});
}
const Action__SvelteComponent_ = $$render();
type Action__SvelteComponent_ = InstanceType<typeof Action__SvelteComponent_>;
export default Action__SvelteComponent_;
