/* oxlint-disable no-await-in-loop -- A wait asks again only after the last answer. */
// Waits for what the editor shows later, such as the answer of a server that still starts.

const PATIENCE_MS = 60_000;

/** The first value `probe` gives that is not `undefined`, asked again until the patience ends. */
export async function until<T>(
	what: string,
	probe: () => T | undefined | Promise<T | undefined>,
): Promise<T> {
	const end = Date.now() + PATIENCE_MS;
	while (Date.now() < end) {
		const value = await probe();
		if (value !== undefined) return value;
		await new Promise((resolve) => setTimeout(resolve, 200));
	}
	throw new Error(`no ${what} within ${PATIENCE_MS} ms`);
}
