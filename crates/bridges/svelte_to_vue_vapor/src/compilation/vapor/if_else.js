const $$if_else = (test, render, otherwise) => {
	const branches = [render, otherwise];
	const chain = 2;
	return $$v_createIf(
		() => (test() ? 0 : 1),
		(index) => branches[index](),
		chain,
	);
};
