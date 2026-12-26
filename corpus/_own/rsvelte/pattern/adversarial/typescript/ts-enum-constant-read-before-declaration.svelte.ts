export const now = (() => {
	enum E {
		A = c,
		B,
	}
	return E;
})();

export const later = () => {
	enum E {
		A = c,
		B,
	}
	return E;
};

export class K {
	static s = (() => {
		enum E {
			A = c,
		}
		return E;
	})();
	x = (() => {
		enum E {
			A = c,
		}
		return E;
	})();
}

const c = 1;
