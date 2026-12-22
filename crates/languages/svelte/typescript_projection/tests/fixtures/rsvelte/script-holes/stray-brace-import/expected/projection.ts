;
import StrayBrace from './stray-brace.svelte';
;
import Legacy from './stray-brace-legacy.svelte';
;
import JavaScript from './stray-brace-javascript.svelte';
;
import Async from './stray-brace-async.svelte';
;
import Slot from './stray-brace-slot.svelte';
;
import Generic from './stray-brace-generic.svelte';
;

;

function $$render() {
  
							let legacy: Legacy | undefined;

;

  async () => {
    {
      new (__rsvelte_component(StrayBrace))({
        target: __rsvelte_target(),
        props: {
          "n": "x",
        },
      });
    }
    {
      new (__rsvelte_component(Legacy))({
        target: __rsvelte_target(),
        props: {
          "n": "x",
        },
      });
    }
    {
      new (__rsvelte_component(JavaScript))({
        target: __rsvelte_target(),
        props: {
          "n": "x",
        },
      });
    }
    {
      new (__rsvelte_component(Async))({
        target: __rsvelte_target(),
        props: {
          "n": "x",
        },
      });
    }
    {
      new (__rsvelte_component(Slot))({
        target: __rsvelte_target(),
        props: {
          "n": "x",
        },
      });
    }
    {
      new (__rsvelte_component(Generic))({
        target: __rsvelte_target(),
        props: {
          "v": 1,
          "n": "x",
        },
      });
    }
    {
      legacy = new (__rsvelte_bind_this(__rsvelte_component(Legacy)))({
        target: __rsvelte_target(),
        props: {
          "n": 1,
        },
      });
    }
  };
  return __rsvelte_export_isomorphic<globalThis.Record<string, never>, {}, string>()(__rsvelte_any_event({}), {});
}
const StrayBraceImport__SvelteComponent_ = $$render();
type StrayBraceImport__SvelteComponent_ = InstanceType<typeof StrayBraceImport__SvelteComponent_>;
export default StrayBraceImport__SvelteComponent_;
