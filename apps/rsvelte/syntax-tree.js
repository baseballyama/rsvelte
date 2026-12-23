// Builds the modern AST from its transfer (see rsvelte_svelte_compile's `parse::transfer`):
// tokens, and the JSON arrays of its literals, its node types and its objects' keys. It builds
// the objects JSON.parse would build from the tree's JSON, several times faster.

/** @typedef {{ tokens: Uint32Array, literals: string, kinds: string, keys: string }} Transfer */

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

/**
 * What makes each list of keys, by the JSON text of the list, which every tree shares.
 * @type {Map<string, Make>}
 */
const made = new Map();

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
 * @param {string} text
 * @returns {Make}
 */
function maker(text) {
	let make = made.get(text);
	if (make) return make;
	/** @type {string[]} */
	const keys = JSON.parse(text);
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
	made.set(text, make);
	return make;
}

/**
 * @param {Transfer} transfer
 * @returns {unknown}
 */
export function syntaxTree({ tokens, literals, kinds, keys }) {
	/** @type {unknown[]} */
	const values = JSON.parse(literals);
	/** @type {string[]} */
	const types = JSON.parse(kinds);
	/** @type {Make[]} */
	const makes = JSON.parse(keys).map(maker);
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
