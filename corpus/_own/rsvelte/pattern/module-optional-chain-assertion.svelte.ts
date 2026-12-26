declare const x: any;
export const a = [
	(x?.y as any)?.(),
	(x?.y as any)?.z,
	((x?.y) as any)?.(),
	(x?.y as any).z,
	((x?.y as unknown) as any)?.z,
	(x?.y! as any)?.z,
	1 .toString(),
];
