import { read } from './read.js';

const local = () => 1;
export const imported = () => {
	const value = $derived(read());
	return () => value;
};
export function constant() {
	const { first } = $derived(local());
	return () => first;
}
