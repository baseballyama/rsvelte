// The official Svelte language server's plugins, called in this process on one document at a
// time. The package exports only its server, so its plugins load by their files.
import fs from 'node:fs';
import { createRequire } from 'node:module';
import path from 'node:path';
import { pathToFileURL } from 'node:url';

const SOURCE = path.join(
	fs.realpathSync(path.resolve(import.meta.dirname, '../node_modules/svelte-language-server')),
	'dist/src',
);
const load = createRequire(import.meta.url);

/** A document of the server, which reads its HTML when it is opened. */
export interface ServerDocument {
	readonly brand: unique symbol;
	positionAt(offset: number): Position;
}

interface FoldingRange {
	startLine: number;
	endLine: number;
	kind?: string;
}

export interface Position {
	line: number;
	character: number;
}

interface HtmlSymbol {
	name: string;
	containerName: string;
	location: { range: { start: Position; end: Position } };
}

/** A string a language marks, as code in it. */
interface MarkedString {
	language: string;
	value: string;
}

interface Hover<Contents = string | { kind: string; value: string }> {
	contents: Contents;
	range: { start: Position; end: Position };
}

export interface CompletionItem {
	label: string;
	kind?: number;
	sortText?: string;
	filterText?: string;
	insertText?: string;
	insertTextFormat?: number;
	textEdit?: { range: { start: Position; end: Position }; newText: string };
	documentation?: string | { kind: string; value: string };
	command?: { title: string; command: string };
	detail?: string;
	tags?: number[];
}

interface HtmlPlugin {
	getFoldingRanges(document: ServerDocument): FoldingRange[];
	getCompletions(
		document: ServerDocument,
		position: Position,
	): Promise<{ isIncomplete: boolean; items: CompletionItem[] } | null>;
	getDocumentSymbols(document: ServerDocument): HtmlSymbol[];
	doHover(document: ServerDocument, position: Position): Hover | null;
	getLinkedEditingRanges(
		document: ServerDocument,
		position: Position,
	): { ranges: Range[]; wordPattern: string } | null;
	doTagComplete(document: ServerDocument, position: Position): string | null;
}

/** The plugin that reads a component's markup with the Svelte compiler. */
interface SveltePlugin {
	getSelectionRange(document: ServerDocument, position: Position): Promise<SelectionRange | null>;
	getSvelteDoc(document: ServerDocument): Promise<{ getCompiled(): Promise<unknown> }>;
	/** Each document's compiled component, which the plugin keeps until it is cleared. */
	docManager: Map<ServerDocument, unknown>;
}

/** The plugin that reads a component's style sheet. */
export interface CssPlugin {
	getFoldingRanges(document: ServerDocument): FoldingRange[];
	getDocumentSymbols(document: ServerDocument): HtmlSymbol[];
	doHover(
		document: ServerDocument,
		position: Position,
	): Hover<string | { kind: string; value: string } | (string | MarkedString)[]> | null;
	getCompletions(
		document: ServerDocument,
		position: Position,
	): Promise<{ isIncomplete: boolean; items: CompletionItem[] } | null>;
	getDocumentColors(document: ServerDocument): { color: Color; range: Range }[];
	findDocumentHighlight(
		document: ServerDocument,
		position: Position,
	): { range: Range; kind?: number }[] | null;
	getSelectionRange(document: ServerDocument, position: Position): SelectionRange | null;
	getColorPresentations(
		document: ServerDocument,
		range: Range,
		color: Color,
	): { label: string; textEdit?: { range: Range; newText: string } }[];
}

/** A range and the ranges around it, as the server gives a selection range. */
interface SelectionRange {
	range: Range;
	parent?: SelectionRange;
}

/** A color as the server gives it, each part from 0 to 1. */
interface Color {
	red: number;
	green: number;
	blue: number;
	alpha: number;
}

interface Range {
	start: Position;
	end: Position;
}

interface Documents {
	openClientDocument(item: { uri: string; text: string }): ServerDocument;
	closeDocument(uri: string): void;
}

interface Config {
	updateClientCapabilities(capabilities: unknown): void;
	update(config: unknown): void;
	updateEmmetConfig(config: unknown): void;
}

interface Modules {
	config: Config;
	documents: Documents;
	html: HtmlPlugin;
	css: CssPlugin;
	svelte: SveltePlugin;
}

let modules: Modules | undefined;

/**
 * The server's plugins, set up as Visual Studio Code sets them up: it folds whole lines and shows
 * markdown.
 */
function server(): Modules {
	if (modules) return modules;
	const { Document, DocumentManager } = load(path.join(SOURCE, 'lib/documents/index.js')) as {
		Document: new (url: string, text: string, skipConfigLoading: boolean) => ServerDocument;
		DocumentManager: new (
			create: (item: { uri: string; text: string }) => ServerDocument,
		) => Documents;
	};
	const { LSConfigManager } = load(path.join(SOURCE, 'ls-config.js')) as {
		LSConfigManager: new () => Config;
	};
	const { HTMLPlugin } = load(path.join(SOURCE, 'plugins/html/HTMLPlugin.js')) as {
		HTMLPlugin: new (
			documents: Documents,
			config: unknown,
			files: undefined,
			folders: unknown[],
		) => HtmlPlugin;
	};
	const { CSSPlugin } = load(path.join(SOURCE, 'plugins/css/CSSPlugin.js')) as {
		CSSPlugin: new (
			documents: Documents,
			config: unknown,
			folders: unknown[],
			services: unknown,
		) => CssPlugin;
	};
	const { SveltePlugin } = load(path.join(SOURCE, 'plugins/svelte/SveltePlugin.js')) as {
		SveltePlugin: new (config: unknown) => SveltePlugin;
	};
	const { createLanguageServices } = load(path.join(SOURCE, 'plugins/css/service.js')) as {
		createLanguageServices: (options: { clientCapabilities: unknown }) => unknown;
	};
	const capabilities = {
		textDocument: {
			foldingRange: { lineFoldingOnly: true },
			hover: { contentFormat: ['markdown', 'plaintext'] },
			completion: { completionItem: { documentationFormat: ['markdown', 'plaintext'] } },
		},
	};
	const config = new LSConfigManager();
	config.updateClientCapabilities(capabilities);
	// The tasks svelte.emmet and svelte.css-emmet ask for the abbreviations apart, with `withEmmet`.
	config.update(emmet(false));
	// Without a Svelte configuration, which the server would look for beside the file.
	const documents = new DocumentManager((item) => new Document(item.uri, item.text, true));
	const services = createLanguageServices({ clientCapabilities: capabilities });
	modules = {
		config,
		documents,
		html: new HTMLPlugin(documents, config, undefined, []),
		css: new CSSPlugin(documents, config, [], services),
		svelte: new SveltePlugin(config),
	};
	return modules;
}

/** The configuration that has the server's HTML and CSS parts expand Emmet abbreviations or not. */
const emmet = (on: boolean): object => ({
	html: { completions: { emmet: on } },
	css: { completions: { emmet: on } },
});

/** What `read` resolves to while the server expands Emmet abbreviations. */
export async function withEmmet<T>(read: () => Promise<T>): Promise<T> {
	const { config } = server();
	config.updateEmmetConfig({ showAbbreviationSuggestions: true });
	config.update(emmet(true));
	try {
		return await read();
	} finally {
		config.update(emmet(false));
	}
}

/** What `read` gets of the server's plugins on `text` opened at `filename`. */
export function withDocument<T>(
	filename: string,
	text: string,
	read: (html: HtmlPlugin, opened: ServerDocument, css: CssPlugin) => T,
): T {
	const { documents, html, css } = server();
	const uri = `file:///${filename}`;
	const opened = documents.openClientDocument({ uri, text });
	try {
		return read(html, opened, css);
	} finally {
		documents.closeDocument(uri);
	}
}

/** What `read` resolves to on `text` opened at `filename`, for a feature the server answers later. */
export async function withDocumentAsync<T>(
	filename: string,
	text: string,
	read: (opened: ServerDocument, css: CssPlugin) => Promise<T>,
): Promise<T> {
	const { documents, css } = server();
	const uri = `file:///${filename}`;
	const opened = documents.openClientDocument({ uri, text });
	try {
		return await read(opened, css);
	} finally {
		documents.closeDocument(uri);
	}
}

/**
 * What `read` resolves to on `text` opened at `filename` in this package, for a feature the server
 * answers later: it reads the version of the Svelte it finds from the file, Svelte 5 here.
 */
export async function withDocumentLater<T>(
	filename: string,
	text: string,
	read: (html: HtmlPlugin, opened: ServerDocument, svelte: SveltePlugin) => Promise<T>,
): Promise<T> {
	const { documents, html, svelte } = server();
	const uri = pathToFileURL(path.resolve(import.meta.dirname, '../generated/units', filename)).href;
	const opened = documents.openClientDocument({ uri, text });
	try {
		return await read(html, opened, svelte);
	} finally {
		svelte.docManager.delete(opened);
		documents.closeDocument(uri);
	}
}
