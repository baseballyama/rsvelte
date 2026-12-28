export abstract class Shape {
	abstract get area(): number {
		return 0;
	}
	abstract #id(): string {
		return "";
	}
}

export class Point {
	constructor(public { x, y }: { x: number; y: number }) {}
}
