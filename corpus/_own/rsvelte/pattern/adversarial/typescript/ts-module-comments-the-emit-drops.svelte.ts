interface Options {
	size: number;
}

export function read<
	T,
	// a type parameter's comment
	U = T,
>(value: T, other: U) {
	// kept
	return [value, other];
}

export class Store implements /* erased */ Options {
	// open of a class
	size = 1;

	then(
		// before this
		this: Store,
		next: number,
	) { // open of a body
		return next;
	}
	// before the closing brace
}

export const options = { // open of an object
	size: 1,
};

read(
	1,
	2, // after the trailing comma
);
