// Creates the route files of a SvelteKit project from the explorer, as the Svelte extension's
// commands do; the server writes their text for the project.
import * as vscode from 'vscode';
import type { LanguageClient } from 'vscode-languageclient/node';

type ClientOf = (resource: { uri: vscode.Uri }) => LanguageClient | undefined;

/** Each file the server creates, by the name it takes, with how a menu names it. */
const FILES = [
	['page', '+page.svelte'],
	['pageLoad', '+page.js/ts'],
	['pageServerLoad', '+page.server.js/ts'],
	['layout', '+layout.svelte'],
	['layoutLoad', '+layout.js/ts'],
	['layoutServerLoad', '+layout.server.js/ts'],
	['server', '+server.js/ts'],
	['error', '+error.svelte'],
] as const;

/** The context key that shows the menu, set where a workspace folder depends on SvelteKit. */
const CONTEXT = 'rsvelte.svelteKit';

/** The commands that create route files, one for each file and one that asks which. */
export function createSvelteKitFiles(clientOf: ClientOf): vscode.Disposable {
	void showMenu();
	return vscode.Disposable.from(
		...FILES.map(([name]) =>
			vscode.commands.registerCommand(
				`rsvelte.sveltekit.${name}`,
				(folder?: vscode.Uri, below?: string) => create(clientOf, folder, [name], below),
			),
		),
		vscode.commands.registerCommand('rsvelte.sveltekit.route', async (folder?: vscode.Uri) => {
			const picked = await vscode.window.showQuickPick(
				FILES.map(([name, label]) => ({ label, name })),
				{ canPickMany: true, title: 'SvelteKit files to create' },
			);
			if (picked !== undefined && picked.length > 0)
				await create(
					clientOf,
					folder,
					picked.map((file) => file.name),
				);
		}),
		vscode.workspace.onDidChangeWorkspaceFolders(showMenu),
	);
}

async function showMenu(): Promise<void> {
	const kit = await Promise.all(
		(vscode.workspace.workspaceFolders ?? []).map(async (folder) => {
			try {
				const manifest = await vscode.workspace.fs.readFile(
					vscode.Uri.joinPath(folder.uri, 'package.json'),
				);
				return new TextDecoder().decode(manifest).includes('"@sveltejs/kit"');
			} catch {
				return false;
			}
		}),
	);
	await vscode.commands.executeCommand('setContext', CONTEXT, kit.includes(true));
}

/** Creates `files` in a folder below `folder`, the explorer's: `given`, or the one the user names. */
async function create(
	clientOf: ClientOf,
	folder: vscode.Uri | undefined,
	files: readonly string[],
	given?: string,
): Promise<void> {
	const base =
		folder ??
		(vscode.window.activeTextEditor
			? vscode.Uri.joinPath(vscode.window.activeTextEditor.document.uri, '..')
			: vscode.workspace.workspaceFolders?.[0]?.uri);
	if (base === undefined) return;
	const client = clientOf({ uri: base });
	if (client === undefined) {
		void vscode.window.showWarningMessage('rsvelte does not run in this folder.');
		return;
	}
	const below =
		given ??
		(await vscode.window.showInputBox({
			prompt: 'The folder of the files, relative to this one',
			value: '/',
		}));
	if (below === undefined) return;
	const directory = vscode.Uri.joinPath(base, below);
	const edit = await client.sendRequest<unknown>('$/createSvelteKitFiles', {
		directory: directory.toString(),
		files,
	});
	if (edit === null) return;
	const workspaceEdit = await client.protocol2CodeConverter.asWorkspaceEdit(
		edit as Parameters<LanguageClient['protocol2CodeConverter']['asWorkspaceEdit']>[0],
	);
	if (workspaceEdit === undefined) return;
	await vscode.workspace.applyEdit(workspaceEdit);
	const created = workspaceEdit.entries().map(([uri]) => uri);
	await Promise.all(
		created.map(async (uri) => (await vscode.workspace.openTextDocument(uri)).save()),
	);
	if (created[0] !== undefined) await vscode.window.showTextDocument(created[0]);
}
