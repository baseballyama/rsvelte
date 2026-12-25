// Builds the modern AST from its transfer (see rsvelte_svelte_compile's `parse::transfer`):
// tokens, the JSON arrays of its literals and node types, and the keys of the object indexes
// this module does not hold yet. It builds the objects JSON.parse would build from the tree's
// JSON, several times faster.

/**
 * @typedef {{
 *   tokens: Uint32Array, literals: string, kinds: string, epoch: number, first: number, keys: string
 * }} Transfer
 */

const NULL = 0;
const TRUE = 1;
const INTEGER = 3;
const LITERAL = 4;
const ARRAY = 5;
const OBJECT = 6;
const KIND = 7;

/**
 * Makes an object of a list of keys from the values `next` reads, one per key in order.
 * @typedef {(next: () => unknown) => Record<string, unknown>} Make
 */

/** The epoch of the object indexes `makes` holds, which the addon keeps across trees. */
let epoch = 0;
/** @type {Make[]} */
const makes = [];

/**
 * What to tell the addon this module holds: the epoch and how many object indexes of it.
 * @returns {[number, number]}
 */
export function held() {
	return [epoch, makes.length];
}

/**
 * Whether the page lets a script make functions, which build each object with a literal: the
 * fastest way an engine has.
 */
const functionsAllowed = (() => {
	try {
		// oxlint-disable-next-line no-new-func -- tests the page's content security policy
		return typeof new Function('') === 'function';
	} catch {
		return false;
	}
})();

/**
 * @param {string[]} keys
 * @returns {Make}
 */
function maker(keys) {
	/** @type {Make} */
	let make;
	if (functionsAllowed) {
		const fields = keys.map((key) => `${JSON.stringify(key)}:next()`).join(',');
		// oxlint-disable-next-line no-new-func -- the keys come from the compiler, not the page
		make = /** @type {Make} */ (new Function('next', `return {${fields}}`));
	} else {
		make = (next) => {
			/** @type {Record<string, unknown>} */
			const object = {};
			for (const key of keys) object[key] = next();
			return object;
		};
	}
	if (keys.includes('bigint') || keys.includes('regex')) {
		const literal = make;
		make = (next) => revive(literal(next));
	}
	return make;
}

/**
 * Gives a literal the value JSON cannot hold: a bigint or a regular expression.
 * @param {Record<string, any>} node
 */
function revive(node) {
	if (node.type === 'Literal' && node.value === null) {
		if (typeof node.bigint === 'string') node.value = BigInt(node.bigint);
		else if (node.regex) {
			try {
				node.value = new RegExp(node.regex.pattern, node.regex.flags);
			} catch {
				// A flag this engine does not know leaves the value null, as acorn does.
			}
		}
	}
	return node;
}

/**
 * @param {Transfer} transfer
 * @returns {unknown}
 */
export function syntaxTree(transfer) {
	const { tokens, literals, kinds } = transfer;
	epoch = transfer.epoch;
	makes.length = transfer.first;
	for (const keys of /** @type {string[][]} */ (JSON.parse(transfer.keys))) {
		makes.push(maker(keys));
	}
	/** @type {unknown[]} */
	const values = JSON.parse(literals);
	/** @type {string[]} */
	const types = JSON.parse(kinds);
	let at = 0;
	/** @returns {unknown} */
	const next = () => {
		const token = /** @type {number} */ (tokens[at++]);
		const tag = token & 7;
		// The most common first: positions, then nodes.
		if (tag === INTEGER) return token >>> 3;
		if (tag === OBJECT) return /** @type {Make} */ (makes[token >>> 3])(next);
		if (tag === LITERAL) return values[token >>> 3];
		if (tag === KIND) return types[token >>> 3];
		if (tag === ARRAY) {
			const number = token >>> 3;
			// oxlint-disable-next-line unicorn/no-new-array -- an array of its length fills fastest
			const array = new Array(number);
			for (let index = 0; index < number; index++) array[index] = next();
			return array;
		}
		// The rest is null, true or false.
		return tag === NULL ? null : tag === TRUE;
	};
	return next();
}
