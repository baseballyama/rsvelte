import { computed as $$v_computed, createFor as $$v_createFor, createIf as $$v_createIf, defineVaporComponent as $$v_defineVaporComponent, insert as $$v_insert, on as $$v_on, renderEffect as $$v_renderEffect, setText as $$v_setText, template as $$v_template } from "vue";
import { customRef as $$createState } from "vue";
const $$each = (c) => c == null ? [] : Array.from(c);
const $$state_marker = Symbol();
const $$state_deleted = Symbol();
const $$state_equal = (left, right) => left === right || left !== left && right !== right;
const $$state_source = (initial, convert = false) => {
	let current = initial;
	const source = $$createState((track, trigger) => ({
		get() {
			track();
			return current;
		},
		set(value) {
			const next = convert ? $$state_proxy(value) : value;
			if (!$$state_equal(current, next)) {
				current = next;
				trigger();
			}
		}
	}));
	source.peek = () => current;
	return source;
};
const $$ref = (value) => $$state_source($$state_proxy(value), true);
const $$state_proxy = (value) => {
	if (value === null || typeof value !== "object" || $$state_marker in value) return value;
	const prototype = Object.getPrototypeOf(value);
	if (prototype !== Object.prototype && prototype !== Array.prototype) return value;
	const array = Array.isArray(value);
	const sources = new Map();
	const version = $$state_source(0);
	let revision = 0;
	const changed = () => {
		version.value = ++revision;
	};
	const write = (property, next) => {
		let source = sources.get(property);
		if (!source) {
			source = $$state_source(next);
			sources.set(property, source);
		} else source.value = next;
	};
	if (array) sources.set("length", $$state_source(value.length));
	return new Proxy(value, {
		get(target, property, receiver) {
			if (property === $$state_marker) return target;
			let source = sources.get(property);
			const exists = property in target;
			if (!source && (!exists || Object.getOwnPropertyDescriptor(target, property)?.writable)) {
				source = $$state_source(exists ? $$state_proxy(target[property]) : $$state_deleted);
				sources.set(property, source);
			}
			if (!source) return Reflect.get(target, property, receiver);
			const result = source.value;
			return result === $$state_deleted ? undefined : result;
		},
		set(target, property, next, receiver) {
			const source = sources.get(property);
			const existed = source ? source.peek() !== $$state_deleted : property in target;
			if (array && property === "length") {
				const length = sources.get("length").peek();
				for (let index = next; index < length; index++) {
					if (sources.has(String(index)) || index in target) write(String(index), $$state_deleted);
				}
			}
			const descriptor = Object.getOwnPropertyDescriptor(target, property);
			if (source || !existed || descriptor?.writable) write(property, $$state_proxy(next));
			if (descriptor?.set) descriptor.set.call(receiver, next);
			if (!existed) {
				if (array && typeof property === "string") {
					const index = Number(property);
					const length = sources.get("length");
					if (Number.isInteger(index) && index >= length.peek()) length.value = index + 1;
				}
				changed();
			}
			return true;
		},
		deleteProperty(target, property) {
			if (sources.has(property) || property in target) {
				write(property, $$state_deleted);
				changed();
			}
			return true;
		},
		has(target, property) {
			if (property === $$state_marker) return true;
			let source = sources.get(property);
			const exists = Reflect.has(target, property);
			if (!source && (!exists || Object.getOwnPropertyDescriptor(target, property)?.writable)) {
				source = $$state_source(exists ? $$state_proxy(target[property]) : $$state_deleted);
				sources.set(property, source);
			}
			return source ? source.value !== $$state_deleted : exists;
		},
		ownKeys(target) {
			version.value;
			const keys = Reflect.ownKeys(target).filter((key) => !sources.has(key) || sources.get(key).peek() !== $$state_deleted);
			sources.forEach((source, key) => {
				if (source.peek() !== $$state_deleted && !(key in target)) keys.push(key);
			});
			return keys;
		},
		getOwnPropertyDescriptor(target, property) {
			this.has(target, property);
			const descriptor = Object.getOwnPropertyDescriptor(target, property);
			const source = sources.get(property);
			if (!source) return descriptor;
			const current = source.value;
			if (current === $$state_deleted) return undefined;
			if (descriptor && "value" in descriptor) return {
				...descriptor,
				value: current
			};
			return {
				value: current,
				writable: true,
				enumerable: true,
				configurable: true
			};
		},
		defineProperty(target, property, descriptor) {
			if (!("value" in descriptor) || descriptor.configurable === false || descriptor.enumerable === false || descriptor.writable === false) {
				throw new TypeError("state_descriptors_fixed");
			}
			write(property, descriptor.value);
			return true;
		},
		setPrototypeOf() {
			throw new TypeError("state_prototype_fixed");
		}
	});
};
const $$v_n0 = $$v_template("<button>");
const $$v_n2 = $$v_template("<span>change</span>");
const $$v_n5 = $$v_template("<span> </span>");
const $$v_n9 = $$v_template("<p>");
const $$v_n11 = $$v_template(" ");
const $$v_n14 = $$v_template("<p>");
const $$v_n16 = $$v_template("<span>empty</span>");
const $$if_else = (test, render, otherwise) => {
	const branches = [render, otherwise];
	const chain = 2;
	return $$v_createIf(() => test() ? 0 : 1, (index) => branches[index](), chain);
};
const $$v_n21 = $$v_template("<span> </span>");
const $$v_n25 = $$v_template("<i>");
const $$v_n27 = $$v_template("<span>repeat</span>");
export default $$v_defineVaporComponent({
	inheritAttrs: false,
	setup(__props) {
		const count = $$ref(2);
		function items() {
			return Array.from({ length: count.value }, (_, index) => index);
		}
		const $$v_n1 = $$v_n0();
		const $$v_n3 = $$v_n2();
		const $$v_n4 = $$v_n3.firstChild;
		$$v_insert([$$v_n4], $$v_n1);
		$$v_on($$v_n1, "click", () => count.value = count.value === 0 ? 3 : count.value - 1);
		const $$v_n6 = $$v_n5();
		const $$v_n7 = $$v_n6.firstChild;
		const $$v_n8 = $$v_computed(() => items());
		const $$v_n20 = $$v_createFor(() => [$$each($$v_n8.value)], ($$each_collection_200) => {
			const $$v_n19 = $$if_else(() => $$each_collection_200.value.length, () => {
				const $$v_n13 = $$v_createFor(() => $$each_collection_200.value, (item) => {
					const $$v_n10 = $$v_n9();
					const $$v_n12 = $$v_n11();
					$$v_insert([$$v_n12], $$v_n10);
					$$v_renderEffect(() => {
						$$v_setText($$v_n12, `${item.value ?? ""}`);
					});
					return $$v_n10;
				});
				return $$v_n13;
			}, () => {
				const $$v_n15 = $$v_n14();
				const $$v_n17 = $$v_n16();
				const $$v_n18 = $$v_n17.firstChild;
				$$v_insert([$$v_n18], $$v_n15);
				return $$v_n15;
			});
			return [$$v_n19];
		});
		const $$v_n22 = $$v_n21();
		const $$v_n23 = $$v_n22.firstChild;
		const $$v_n24 = $$v_computed(() => items());
		const $$v_n30 = $$v_createFor(() => $$each($$v_n24.value), ($$each_item_263) => {
			const $$v_n26 = $$v_n25();
			const $$v_n28 = $$v_n27();
			const $$v_n29 = $$v_n28.firstChild;
			$$v_insert([$$v_n29], $$v_n26);
			return $$v_n26;
		});
		return [
			$$v_n1,
			$$v_n7,
			$$v_n20,
			$$v_n23,
			$$v_n30
		];
	}
});
