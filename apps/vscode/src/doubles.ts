// Hides the type errors that VS Code's own TypeScript shows in the same script, so that each shows
// once.
import * as vscode from 'vscode';
import type { HandleDiagnosticsSignature } from 'vscode-languageclient/node';
import { unseen } from './unseen.ts';

/** What the server published last for a file, and the part of it that is shown. */
interface Published {
	uri: vscode.Uri;
	given: vscode.Diagnostic[];
	shown: vscode.Diagnostic[];
	show: HandleDiagnosticsSignature;
}

/** The middleware of one client, which follows what others show until it is cleared. */
export function withoutDoubles(): {
	handleDiagnostics: (
		uri: vscode.Uri,
		diagnostics: vscode.Diagnostic[],
		next: HandleDiagnosticsSignature,
	) => void;
	clear: () => void;
} {
	const files = new Map<string, Published>();
	const choose = ({ uri, given, shown }: Published) =>
		unseen(given, vscode.languages.getDiagnostics(uri), shown);
	const following = vscode.languages.onDidChangeDiagnostics(({ uris }) => {
		for (const uri of uris) {
			const file = files.get(uri.toString());
			if (file === undefined) continue;
			const chosen = choose(file);
			// Showing them is a change too, which must not lead to the next.
			if (chosen.length === file.shown.length && chosen.every((d, i) => d === file.shown[i]))
				continue;
			file.shown = chosen;
			file.show(uri, chosen);
		}
	});
	return {
		handleDiagnostics(uri, given, show) {
			const shown = files.get(uri.toString())?.shown ?? [];
			const file = { uri, given, shown, show };
			file.shown = choose(file);
			if (given.length > 0) files.set(uri.toString(), file);
			else files.delete(uri.toString());
			show(uri, file.shown);
		},
		clear() {
			following.dispose();
			files.clear();
		},
	};
}
