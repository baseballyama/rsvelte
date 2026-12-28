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

const lint = { seconds: 0.059, megabytes: 26 };
const format = { seconds: 0.015, megabytes: 13 };

/** Measured in December 2026. The README of the repository has the same table. */
export const tasks: Task[] = [
	{
		name: 'Lint',
		comparisons: [
			{
				tool: 'ESLint, 1 thread (its default)',
				other: { seconds: 22.81, megabytes: 652 },
				rsvelte: lint,
			},
			{
				tool: 'ESLint, --concurrency=auto',
				other: { seconds: 7.05, megabytes: 4340 },
				rsvelte: lint,
			},
		],
	},
	{
		name: 'Format check',
		comparisons: [
			{ tool: 'prettier', other: { seconds: 11.53, megabytes: 319 }, rsvelte: format },
			{ tool: 'oxfmt', other: { seconds: 0.061, megabytes: 145 }, rsvelte: format },
			{ tool: 'tidy', other: { seconds: 0.021, megabytes: 17 }, rsvelte: format },
		],
	},
	{
		name: 'Type check',
		comparisons: [
			{
				tool: 'svelte-check, both on TypeScript 7',
				other: { seconds: 8.67, megabytes: 1170 },
				rsvelte: { seconds: 2.6, megabytes: 1080 },
			},
			{
				tool: 'svelte-check, both on tsrs',
				other: { seconds: 7.91, megabytes: 880 },
				rsvelte: { seconds: 1.84, megabytes: 767 },
			},
		],
	},
	{
		name: 'Compile',
		comparisons: [
			{
				tool: 'svelte/compiler on 1 thread, rsvelte on 16',
				other: { seconds: 5.29, megabytes: 280 },
				rsvelte: { seconds: 0.056, megabytes: 354 },
			},
		],
	},
	{
		name: 'Vite build',
		comparisons: [
			{
				tool: 'svelte/compiler',
				other: { seconds: 4.99, megabytes: 1210 },
				rsvelte: { seconds: 1.84, megabytes: 587 },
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
