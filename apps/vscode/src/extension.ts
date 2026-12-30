// Starts `rsvelte lsp` for each workspace folder that installs @rsvelte/cli, so each folder is
// served by its own version of rsvelte, in that folder, as its commands run there.
import path from 'node:path';
import * as vscode from 'vscode';
import { type LanguageClient, State } from 'vscode-languageclient/node';
import { FolderClient } from './client.ts';
import { showCompiled } from './compiled.ts';
import { withoutDoubles } from './doubles.ts';
import { extractComponent } from './extract.ts';
import { outermost } from './folders.ts';
import { SHOW_LOCATIONS, showLocations } from './locations.ts';
import { findProgram } from './program.ts';
import { findComponentReferences, findFileReferences } from './references.ts';
import { settingsOf } from './settings.ts';
import { createSvelteKitFiles } from './sveltekit.ts';
import { closeTags } from './tags.ts';

/** The languages `rsvelte lsp` lints and formats. */
const LANGUAGES = ['svelte', 'javascript', 'javascriptreact', 'typescript', 'typescriptreact'];

let output: vscode.LogOutputChannel;
let clients: LanguageClient[] = [];
/** Starts and stops one after another, however fast the events that ask for them come. */
let queue = Promise.resolve();

export async function activate(context: vscode.ExtensionContext): Promise<void> {
	output = vscode.window.createOutputChannel('rsvelte', { log: true });
	context.subscriptions.push(
		output,
		vscode.commands.registerCommand('rsvelte.restartServer', restart),
		vscode.commands.registerCommand('rsvelte.showOutputChannel', () => output.show()),
		vscode.commands.registerCommand(SHOW_LOCATIONS, showLocations),
		showCompiled(clientOf),
		findFileReferences(clientOf),
		findComponentReferences(clientOf),
		closeTags(clientOf),
		createSvelteKitFiles(clientOf),
		extractComponent(clientOf),
		vscode.workspace.onDidChangeWorkspaceFolders(restart),
		vscode.workspace.onDidChangeConfiguration((event) => {
			if (
				event.affectsConfiguration('rsvelte.enable') ||
				event.affectsConfiguration('rsvelte.path') ||
				event.affectsConfiguration('rsvelte.typescript')
			)
				void restart();
		}),
	);
	if (vscode.extensions.getExtension('svelte.svelte-vscode') !== undefined)
		void vscode.window.showWarningMessage(
			'rsvelte offers what the Svelte extension does. Disable the Svelte extension, or each hover, completion and problem shows twice.',
		);
	await restart();
}

export function deactivate(): Promise<void> {
	return (queue = queue.then(stop));
}

function restart(): Promise<void> {
	queue = queue
		.then(async () => {
			await stop();
			return start();
		})
		// A failed start must not stop every later one.
		.catch((error: unknown) => output.error(`rsvelte did not start: ${String(error)}`));
	return queue;
}

/** The running client whose folder holds `document`. */
/** The client of the folder that holds `resource`, or that it is. */
function clientOf(resource: { uri: vscode.Uri }): LanguageClient | undefined {
	return clients.find((client) => {
		const folder = client.clientOptions.workspaceFolder?.uri.fsPath;
		return folder !== undefined && (resource.uri.fsPath + path.sep).startsWith(folder + path.sep);
	});
}

async function stop(): Promise<void> {
	const stopping = clients;
	clients = [];
	await Promise.all(stopping.map((client) => client.stop().catch(() => undefined)));
}

async function start(): Promise<void> {
	const folders = (vscode.workspace.workspaceFolders ?? []).filter((f) => f.uri.scheme === 'file');
	const programs = await Promise.all(folders.map(programOf));
	const served = folders.flatMap((folder, i) => {
		const program = programs[i];
		return program === undefined ? [] : [{ folder, program }];
	});
	// A folder inside another served one is served by the outer folder's server, never by two.
	const started = await Promise.all(outermost(served, (s) => s.folder.uri.fsPath).map(serve));
	clients = started.filter((client) => client !== undefined);
}

/** The running client of `folder`'s server, or `undefined` when it does not start. */
async function serve({
	folder,
	program,
}: {
	folder: vscode.WorkspaceFolder;
	program: string;
}): Promise<LanguageClient | undefined> {
	const typescript = vscode.workspace
		.getConfiguration('rsvelte', folder)
		.get<'on' | 'off'>('typescript', 'on');
	const doubles = withoutDoubles();
	const client = new FolderClient(
		'rsvelte',
		`rsvelte (${folder.name})`,
		{
			command: program,
			args: ['lsp', ...(typescript === 'off' ? ['--no-typescript'] : [])],
			options: { cwd: folder.uri.fsPath },
		},
		{
			documentSelector: LANGUAGES.map((language) => ({
				scheme: 'file',
				language,
				pattern: { baseUri: folder.uri.toString(), pattern: '**/*' },
			})),
			workspaceFolder: folder,
			outputChannel: output,
			initializationOptions: {
				codeLensShowLocationsCommandName: SHOW_LOCATIONS,
				// VS Code's own TypeScript answers in scripts, but reads no component. An option rather
				// than an argument, which an older rsvelte would refuse.
				typescriptFiles: 'components',
			},
			middleware: {
				handleDiagnostics: doubles.handleDiagnostics,
				workspace: settingsOf(folder),
			},
		},
	);
	client.onDidChangeState(({ newState }) => {
		if (newState === State.Stopped) doubles.clear();
	});
	try {
		await client.start();
		output.info(`${folder.name}: serving with ${program}`);
		return client;
	} catch (error) {
		output.error(`${folder.name}: ${program} lsp did not start: ${String(error)}`);
		return undefined;
	}
}

/** The program that serves `folder`, or `undefined`, said in the output, when none does. */
async function programOf(folder: vscode.WorkspaceFolder): Promise<string | undefined> {
	if (!vscode.workspace.getConfiguration('rsvelte', folder).get<boolean>('enable', true))
		return undefined;
	const configured = vscode.workspace.getConfiguration('rsvelte').get<string>('path', '');
	if (configured !== '') return configured;
	const found = await findProgram(folder.uri.fsPath);
	if (found === undefined) {
		output.info(`${folder.name}: @rsvelte/cli is not installed, so rsvelte does not run`);
		return undefined;
	}
	if ('problem' in found) {
		output.warn(`${folder.name}: ${found.problem}`);
		void vscode.window.showWarningMessage(`rsvelte: ${found.problem}`);
		return undefined;
	}
	return found.program;
}
