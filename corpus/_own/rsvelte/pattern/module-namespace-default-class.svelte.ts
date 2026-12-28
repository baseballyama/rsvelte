export namespace Shapes {
	export default class Circle {
		radius: number;

		constructor(radius: number) {
			this.radius = radius;
		}
	}

	export const unit = new Circle(1);
}

namespace Anonymous {
	export default class {
		name = 'anonymous';
	}
}

export const anonymous = Anonymous;
