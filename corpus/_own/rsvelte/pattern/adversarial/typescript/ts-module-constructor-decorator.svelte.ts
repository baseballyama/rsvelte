function logged(value: unknown, context: unknown) {
	return value;
}

export class Counter {
	count = $state(0);

	@logged
	constructor() {}
}
