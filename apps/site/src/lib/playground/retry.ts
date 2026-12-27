type Fetch = (...request: Parameters<typeof fetch>) => Promise<Response>;

/**
 * `request`, repeated after each of the delays (milliseconds) while the connection or the server
 * fails. A response such as 404 is final. The last failure reaches the caller as it is.
 */
export function retrying(request: Fetch, [delay, ...later]: number[] = [1000, 3000]): Fetch {
	if (delay === undefined) return request;
	return async (...parameters) => {
		const response = await request(...parameters).catch(() => undefined);
		if (response && response.status < 500) return response;
		await new Promise((resolve) => setTimeout(resolve, delay));
		return retrying(request, later)(...parameters);
	};
}
