interface Measurement {
	seconds: number;
	megabytes: number;
}

interface Comparison {
	tool: string;
	other: Measurement;
	rsvelte: Measurement;
}

interface Task {
	name: string;
	comparisons: Comparison[];
}

const lint = { seconds: 0.089, megabytes: 57 };
const format = { seconds: 0.015, megabytes: 28 };

/** Measured in December 2026. The README of the repository has the same table. */
export const tasks: Task[] = [
	{
		name: 'Lint',
		comparisons: [
			{
				tool: 'ESLint, 1 thread (its default)',
				other: { seconds: 24.49, megabytes: 631 },
				rsvelte: lint,
			},
			{
				tool: 'ESLint, --concurrency=auto',
				other: { seconds: 7.22, megabytes: 4180 },
				rsvelte: lint,
			},
		],
	},
	{
		name: 'Format check',
		comparisons: [
			{ tool: 'prettier', other: { seconds: 11.99, megabytes: 327 }, rsvelte: format },
			{ tool: 'oxfmt', other: { seconds: 0.058, megabytes: 145 }, rsvelte: format },
			{ tool: 'tidy', other: { seconds: 0.021, megabytes: 17 }, rsvelte: format },
		],
	},
	{
		name: 'Type check',
		comparisons: [
			{
				tool: 'svelte-check, both on TypeScript 7',
				other: { seconds: 9.11, megabytes: 1180 },
				rsvelte: { seconds: 3.05, megabytes: 1240 },
			},
			{
				tool: 'svelte-check, both on tsrs',
				other: { seconds: 8.31, megabytes: 886 },
				rsvelte: { seconds: 2.02, megabytes: 837 },
			},
		],
	},
	{
		name: 'Compile',
		comparisons: [
			{
				tool: 'svelte/compiler, both on 1 thread',
				other: { seconds: 5.25, megabytes: 283 },
				rsvelte: { seconds: 0.708, megabytes: 38 },
			},
			{
				tool: 'svelte/compiler, both on 16 threads',
				other: { seconds: 1.12, megabytes: 2180 },
				rsvelte: { seconds: 0.058, megabytes: 356 },
			},
		],
	},
	{
		name: 'Vite build',
		comparisons: [
			{
				tool: 'svelte/compiler',
				other: { seconds: 4.9, megabytes: 1210 },
				rsvelte: { seconds: 1.87, megabytes: 574 },
			},
		],
	},
];

export function duration(seconds: number): string {
	return seconds < 1 ? `${Math.round(seconds * 1000)} ms` : `${seconds.toFixed(2)} s`;
}

export function memory(megabytes: number): string {
	return megabytes < 1000 ? `${megabytes} MB` : `${(megabytes / 1000).toFixed(2)} GB`;
}

/** How many times as fast rsvelte is, with two significant digits. */
export function speed({ other, rsvelte }: Comparison): string {
	const digits = (other.seconds / rsvelte.seconds).toPrecision(2);
	return `${digits.includes('e') ? Number(digits) : digits}×`;
}
