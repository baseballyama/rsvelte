;
import Legacy from './legacy.svelte';;
import LegacyExport from './legacy-export.svelte';;
import TemplateAwait from './template-await.svelte';;
import Events from './events.svelte';;
import Slots from './slots.svelte';;
import OwnRecord from './own-record.svelte';;
import RunesSlotsInterface from './runes-slots-interface.svelte';;
import RunesSlotsRead from './runes-slots-read.svelte';;
import LegacySlotsInterface from './legacy-slots-interface.svelte';;
import EmptyEvents from './empty-events.svelte';;
import DispatchedEvents from './dispatched-events.svelte';;
import ForwardedEvents from './forwarded-events.svelte';;
import StoreNamedState from './store-named-state.svelte';;

;

function $$render() {
  
	
	
	
	
	
	
	
	
	
	
	
	
	
	let legacy: Legacy | undefined = $state();
	const types: number[] = [Legacy, LegacyExport, TemplateAwait, Events, Slots, RunesSlotsInterface, RunesSlotsRead, LegacySlotsInterface, EmptyEvents, DispatchedEvents, ForwardedEvents, StoreNamedState];

;

  async () => {
    {
      legacy = new (__rsvelte_bind_this(__rsvelte_component(Legacy)))({
        target: __sveltets_2_any(),
        props: {
          "foo": "s",
        },
      });
    }
    {
      new (__rsvelte_component(LegacyExport))({
        target: __sveltets_2_any(),
        props: {
          "foo": "s",
        },
      });
    }
    {
      new (__rsvelte_component(TemplateAwait))({
        target: __sveltets_2_any(),
        props: {
          "foo": "s",
        },
      });
    }
    {
      new (__rsvelte_component(Events))({
        target: __sveltets_2_any(),
        props: {
          "foo": "s",
        },
      });
    }
    {
      new (__rsvelte_component(Slots))({
        target: __sveltets_2_any(),
        props: {
          "foo": "s",
        },
      });
    }
    {
      new (__rsvelte_component(OwnRecord))({
        target: __sveltets_2_any(),
        props: {
          "foo": "s",
        },
      });
    }
    {
      new (__rsvelte_component(RunesSlotsInterface))({
        target: __sveltets_2_any(),
        props: {
          "foo": "s",
        },
      });
    }
    {
      new (__rsvelte_component(RunesSlotsRead))({
        target: __sveltets_2_any(),
        props: {
          "foo": "s",
        },
      });
    }
    {
      new (__rsvelte_component(LegacySlotsInterface))({
        target: __sveltets_2_any(),
        props: {
          "foo": "s",
        },
      });
    }
    {
      new (__rsvelte_component(EmptyEvents))({
        target: __sveltets_2_any(),
        props: {
          "foo": "s",
        },
      });
    }
    {
      new (__rsvelte_component(DispatchedEvents))({
        target: __sveltets_2_any(),
        props: {
          "foo": "s",
        },
      });
    }
    {
      new (__rsvelte_component(ForwardedEvents))({
        target: __sveltets_2_any(),
        props: {
          "foo": "s",
        },
      });
    }
    {
      new (__rsvelte_component(StoreNamedState))({
        target: __sveltets_2_any(),
        props: {
          "foo": "s",
        },
      });
    }
  };
  return __rsvelte_export_component<globalThis.Record<string, never>, {}, "">();
}
const Import__SvelteComponent_ = $$render();
type Import__SvelteComponent_ = ReturnType<typeof Import__SvelteComponent_>;
export default Import__SvelteComponent_;
