<script lang="ts">
	import {
		autocompletion,
		closeBrackets,
		closeBracketsKeymap,
		completionKeymap,
	} from '@codemirror/autocomplete';
	import { defaultKeymap, history, historyKeymap, indentWithTab } from '@codemirror/commands';
	import { css } from '@codemirror/lang-css';
	import { javascript } from '@codemirror/lang-javascript';
	import {
		bracketMatching,
		HighlightStyle,
		indentOnInput,
		indentUnit,
		syntaxHighlighting,
	} from '@codemirror/language';
	import { setDiagnostics, type Diagnostic } from '@codemirror/lint';
	import { highlightSelectionMatches, search, searchKeymap } from '@codemirror/search';
	import {
		EditorState,
		StateEffect,
		StateField,
		type Extension,
		type Text,
	} from '@codemirror/state';
	import {
		drawSelection,
		Decoration,
		EditorView,
		highlightActiveLine,
		highlightActiveLineGutter,
		keymap,
		lineNumbers,
	} from '@codemirror/view';
	import { tags } from '@lezer/highlight';
	import { svelte } from '@replit/codemirror-lang-svelte';
	import { untrack } from 'svelte';
	import type { Position, Problem } from './problems.ts';
	import type { SourceRange } from './syntax-tree.ts';

	let {
		value = $bindable(),
		file,
		label,
		readonly = false,
		problems,
		pointed,
		selection = $bindable(),
	}: {
		value: string;
		/** The file on show. Each file keeps its own cursor and undo history. */
		file: string;
		label: string;
		readonly?: boolean;
		/** The marks to show, or nothing while they are out of date. */
		problems?: Problem[];
		/** A range to light up, such as a node of the syntax tree under the pointer. */
		pointed?: SourceRange;
		selection?: SourceRange;
	} = $props();

	// The colors are CSS variables in app.css, so the light and dark themes both apply.
	const highlight = HighlightStyle.define([
		{ tag: [tags.keyword, tags.operatorKeyword, tags.modifier], color: 'var(--code-keyword)' },
		{ tag: [tags.string, tags.special(tags.string), tags.regexp], color: 'var(--code-string)' },
		{ tag: [tags.number, tags.bool, tags.null, tags.atom], color: 'var(--code-number)' },
		{ tag: [tags.comment, tags.meta], color: 'var(--code-comment)', fontStyle: 'italic' },
		{ tag: [tags.tagName, tags.angleBracket], color: 'var(--code-tag)' },
		{ tag: [tags.attributeName, tags.propertyName], color: 'var(--code-attribute)' },
		{
			tag: [tags.function(tags.variableName), tags.function(tags.propertyName)],
			color: 'var(--code-function)',
		},
		{
			tag: [tags.typeName, tags.className, tags.special(tags.variableName)],
			color: 'var(--code-type)',
		},
	]);

	function language(name: string): Extension {
		const extension = name.split('.').at(-1);
		if (extension === 'svelte') return svelte();
		if (extension === 'css') return css();
		return javascript({ typescript: extension === 'ts' });
	}

	const theme = EditorView.theme({
		'&': { height: '100%', color: 'var(--fg)', background: 'var(--bg)' },
		'&.cm-focused': { outline: 'none' },
		'.cm-scroller': {
			fontFamily: 'var(--code-font)',
			fontSize: '0.8125rem',
			lineHeight: '1.65',
		},
		'.cm-content': { padding: '0.75rem 0', caretColor: 'var(--fg)' },
		'.cm-line': { padding: '0 1rem 0 0.5rem' },
		'.cm-gutters': { background: 'var(--bg)', border: 'none', color: 'var(--faint)' },
		'.cm-lineNumbers .cm-gutterElement': { minWidth: '2.75rem', padding: '0 0.5rem 0 0.75rem' },
		'.cm-activeLine': { background: 'transparent' },
		'.cm-activeLineGutter': { background: 'transparent' },
		'&.cm-focused .cm-activeLine': { background: 'var(--active-line)' },
		'&.cm-focused .cm-activeLineGutter': { color: 'var(--fg)' },
		'.cm-cursor': { borderLeftColor: 'var(--fg)', borderLeftWidth: '2px' },
		'.cm-matchingBracket, &.cm-focused .cm-matchingBracket': {
			outline: '1px solid var(--faint)',
			background: 'transparent',
		},
		'.cm-tooltip': {
			border: '1px solid var(--line)',
			borderRadius: '6px',
			color: 'var(--fg)',
			background: 'var(--chrome)',
			overflow: 'hidden',
		},
		'.cm-tooltip-autocomplete > ul > li[aria-selected]': {
			color: 'var(--fg)',
			background: 'var(--selection)',
		},
		'.cm-diagnostic': { padding: '0.4rem 0.7rem', borderLeftWidth: '3px' },
		'.cm-diagnostic-error': { borderLeftColor: 'var(--error)' },
		'.cm-diagnostic-warning': { borderLeftColor: 'var(--warning)' },
		'.cm-lintRange-error, .cm-lintRange-warning': {
			backgroundImage: 'none',
			textDecoration: 'underline wavy var(--error) 1px',
			textUnderlineOffset: '3px',
		},
		'.cm-lintRange-warning': { textDecorationColor: 'var(--warning)' },
		'.cm-pointed': { borderRadius: '2px', background: 'var(--selection)' },
		'.cm-panels': { color: 'var(--fg)', background: 'var(--chrome)' },
		'.cm-panels-bottom': { borderTop: '1px solid var(--line)' },
		'.cm-textfield': { border: '1px solid var(--line)', background: 'var(--bg)' },
		'.cm-button': {
			border: '1px solid var(--line)',
			borderRadius: '4px',
			backgroundImage: 'none',
			background: 'var(--bg)',
		},
		'&.cm-focused .cm-selectionBackground, .cm-selectionBackground': {
			background: 'var(--selection) !important',
		},
	});

	// State, so the effects below run again once the editor exists.
	let view: EditorView | undefined = $state.raw();

	// An attachment runs again when what it reads changes; the editor is created once.
	const mount = (node: HTMLElement) => untrack(() => create(node));

	// The states of the files that are not on show.
	const states: Record<string, EditorState> = {};
	let shown = untrack(() => file);

	const point = StateEffect.define<SourceRange | undefined>();
	const pointedMark = Decoration.mark({ class: 'cm-pointed' });
	const pointedField = StateField.define({
		create: () => Decoration.none,
		update(marks, { changes, effects, newDoc }) {
			const effect = effects.findLast((candidate) => candidate.is(point));
			if (!effect) return marks.map(changes);
			const { start = 0, end = 0 } = effect.value ?? {};
			const to = Math.min(end, newDoc.length);
			return start < to ? Decoration.set(pointedMark.range(start, to)) : Decoration.none;
		},
		provide: (field) => EditorView.decorations.from(field),
	});

	function readSelection({ from, to } = view!.state.selection.main) {
		selection = { start: from, end: to };
	}

	function createState(): EditorState {
		return EditorState.create({
			doc: value,
			extensions: [
				lineNumbers(),
				drawSelection(),
				bracketMatching(),
				highlightSelectionMatches(),
				search(),
				syntaxHighlighting(highlight),
				theme,
				language(file),
				EditorState.tabSize.of(2),
				EditorView.contentAttributes.of({ 'aria-label': label }),
				readonly
					? [EditorState.readOnly.of(true), keymap.of(searchKeymap)]
					: [
							history(),
							indentOnInput(),
							indentUnit.of('  '),
							closeBrackets(),
							autocompletion(),
							highlightActiveLine(),
							highlightActiveLineGutter(),
							pointedField,
							keymap.of([
								...closeBracketsKeymap,
								...completionKeymap,
								...searchKeymap,
								...defaultKeymap,
								...historyKeymap,
								indentWithTab,
							]),
							EditorView.updateListener.of((update) => {
								if (update.docChanged) value = update.state.doc.toString();
								if (update.selectionSet || update.docChanged) readSelection();
							}),
						],
			],
		});
	}

	function create(node: HTMLElement) {
		view = new EditorView({ parent: node, state: createState() });
		return () => view?.destroy();
	}

	/** Moves the cursor to a position and scrolls to it. */
	export function reveal(position: Position) {
		if (!view) return;
		const at = offset(view.state.doc, position);
		view.dispatch({
			selection: { anchor: at },
			effects: EditorView.scrollIntoView(at, { y: 'center' }),
		});
		view.focus();
	}

	/** Selects a range and scrolls to it. */
	export function select({ start, end }: SourceRange) {
		view?.dispatch({ selection: { anchor: start, head: end }, scrollIntoView: true });
		view?.focus();
	}

	// A 1-based line and column, clamped to the document.
	function offset(doc: Text, { line, column }: Position) {
		if (line > doc.lines) return doc.length;
		const { from, to } = doc.line(Math.max(line, 1));
		return Math.min(from + column - 1, to);
	}

	// Another file, or text from outside; the editor's own typing already matches `value`.
	$effect(() => {
		if (!view) return;
		if (file !== shown) {
			states[shown] = view.state;
			view.setState(states[file] ?? createState());
			shown = file;
			readSelection();
		}
		if (value !== view.state.doc.toString())
			view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: value } });
	});

	$effect(() => {
		view?.dispatch({ effects: point.of(pointed) });
	});

	$effect(() => {
		if (!view || !problems) return;
		const doc = view.state.doc;
		const marks: Diagnostic[] = problems.map((problem) => {
			const from = offset(doc, problem.start);
			return {
				from,
				to: Math.max(from, offset(doc, problem.end)),
				severity: problem.severity,
				message: problem.message,
				source: problem.rule ?? undefined,
			};
		});
		view.dispatch(setDiagnostics(view.state, marks));
	});
</script>

<div class="code" {@attach mount}></div>

<style>
	.code {
		height: 100%;
		min-height: 0;
		overflow: hidden;
	}
</style>
