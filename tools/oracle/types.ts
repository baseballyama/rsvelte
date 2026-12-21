import type { Behaviour } from './behaviour/runtime.ts';

export interface Source {
	id: string;
	url: string | null;
	commit: string | null;
	checkout: string;
	license?: { spdx: string; file: string };
	excluded?: string;
	/** The only tasks that run on the source, when it was made for them. */
	tasks?: string[];
}

/** The generated part of a unit, stored as the attributes of its entry in inputs.pack. */
export interface UnitMeta {
	lang: string;
	mode: string;
	inferredMode?: string;
}

export interface UnitKey {
	family: string;
	source: string;
	/** The file's path in its source repository; also the `filename` passed to oracles. */
	path: string;
}

/** The hand-written part of a unit, its table in corpus/_registry/units.toml. */
export interface UnitTable {
	skip?: Record<string, string>;
	/** Root props and user steps for the behaviour tasks (behaviour/runtime.ts). */
	behaviour?: Behaviour;
}

export interface Unit extends UnitKey, UnitMeta {
	src: string;
	/** Its source's `tasks`. */
	tasks?: string[];
	sourceFile?: string;
	ext: string;
	table: UnitTable;
}

type Admission =
	| { include: true; fields: Omit<UnitMeta, 'lang'> }
	| { include: false; reason: string };

export interface Language {
	id: string;
	/** Top-level corpus/<family>/ directory; languages that belong together share one. */
	family: string;
	/** Extension of the copied input, `input<ext>`. */
	ext: string;
	matches(path: string): boolean;
	admit(src: string, path: string): Admission;
}

type Compare = 'js-ast' | 'js-ast-parens' | 'text' | 'json' | 'lint';

export interface Artifact {
	text: string;
	ext: string;
	compare: Compare;
}

export interface Variant {
	id: string;
	options: Record<string, unknown>;
}

export interface Task {
	id: string;
	/** npm packages whose version the output depends on. */
	oracles: string[];
	variants: Variant[];
	appliesTo(unit: Unit): boolean;
	run(
		unit: Unit,
		src: string,
		variant: Variant,
	): Record<string, Artifact> | Promise<Record<string, Artifact>>;
	/** For a task that sees a source as one project (a type check): given every unit of the source,
	 * the artifacts of those it applies to. */
	runSource?(units: Unit[], variant: Variant): Promise<Map<string, Record<string, Artifact>>>;
	/** What else the comparison needs from the oracle, recorded in oracles.json (the lint rules). */
	lock?: Record<string, unknown>;
	/** Why the output on this machine would depend on more than the oracle's package, if it would;
	 * regen then refuses to run. */
	unreproducible?(): string | undefined;
	/**
	 * For a task whose actual output is not the artifact itself: derives the artifact `ext` from the
	 * implementation's `actual/<task>/<variant>.js`, given as a path (a behaviour trace of emitted code).
	 */
	observe?: { ext: string; derive(unit: Unit, variant: Variant, file: string): Promise<Observed> };
	/**
	 * For a task whose oracle may write JavaScript that does not parse: regen then skips the unit in
	 * unparseable.txt, with `reason`, the parser's message and `tag`, and writes no entry for it.
	 * Without it, such output fails the regen.
	 */
	unparseable?: { reason: string; tag: string };
}

/** An observed artifact, or why the emitted code could not be observed. */
type Observed = { text: string; diff(expected: string): string | null };
