namespace N {
	import A = require('x');
	export const b = A;
}

namespace M {
	export import A = require('x');
}

namespace O {
	namespace P {
		import A = require('x');
		export const b = A;
	}
}

export const y = N.b;
