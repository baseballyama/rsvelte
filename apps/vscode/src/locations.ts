// The command a code lens of TypeScript runs to show the places it counts, such as references.
import * as vscode from 'vscode';

/** The command's name, which `rsvelte lsp` hands TypeScript's checker. */
export const SHOW_LOCATIONS = 'rsvelte.showLocations';

interface Position {
	line: number;
	character: number;
}

export interface Location {
	uri: string;
	range: { start: Position; end: Position };
}

const position = ({ line, character }: Position) => new vscode.Position(line, character);

/** Shows `locations` beside `at` in the document `uri`, as VS Code shows references. */
export function showLocations(uri: string, at: Position, locations: Location[]): Thenable<unknown> {
	const places = locations.map(
		(place) =>
			new vscode.Location(
				vscode.Uri.parse(place.uri),
				new vscode.Range(position(place.range.start), position(place.range.end)),
			),
	);
	return vscode.commands.executeCommand(
		'editor.action.showReferences',
		vscode.Uri.parse(uri),
		position(at),
		places,
	);
}
