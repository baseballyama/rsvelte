export function start() {}

// before the enum
export enum Kind {
	// the first member
	A, /* after a comma */
	B = 2 // after the last member
}

enum Merged /* in the head */ { X /* before a comma */, Y }
enum Merged { // on the brace line
	Z = 9,
	// at the end
}

export namespace Shapes {
	// inside
	export const side = 1; // trailing
	function area() {
		// deep
		return side * side;
	}
	/** a class */
	export class Square {}
	export const size = area();
}

namespace Types {
	// only types
	export type T = number;
}

export const z = Merged.Z;
