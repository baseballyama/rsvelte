export namespace N {
	export const b = 1;
}

namespace P {
	declare const a: number;
	export const b = 1;
	export let c: number;
	c = 2;
	export var d = c;
}

namespace A.B {
	export const x = 1;
}

namespace Q {
	const v = 1;
	export { v };
}

namespace R {
	type T = 1;
	export { T };
}

namespace S {
	export const S = 1;
}

enum E {
	X,
	Y = 5,
	Z,
	W = 'w',
}

export const y = P.b + A.B.x + E.Z + S.S;
