export class Counter {
	readonly private start = 1;
	static public create() {
		return new Counter();
	}
	async public load() {}
}
