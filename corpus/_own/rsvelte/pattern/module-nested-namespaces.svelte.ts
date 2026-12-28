declare const settings: { theme: { dark: boolean } };

export function create(count: number) {
	namespace Counter {
		export let value = count;
		export function increment() {
			value++;
		}
	}
	import Theme = settings.theme;
	if (Theme.dark) namespace Dark {
		export const enabled = true;
	}
	return Counter;
}

{
	namespace Local {
		export type Shape = { size: number };
	}
}

outer: namespace Labeled {
	export const name = 'labeled';
}
