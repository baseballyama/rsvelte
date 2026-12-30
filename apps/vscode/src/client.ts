// The language client of one folder's server.
import {
	type DynamicFeature,
	LanguageClient,
	type StaticFeature,
} from 'vscode-languageclient/node';

/**
 * Leaves out the commands the server names. VS Code holds one command of a name for all extensions
 * and folders, so a second server that names `oxc.fixAll`, oxc's or another folder's, would not
 * start. The server's fixes come as edits, so none needs a command.
 */
export class FolderClient extends LanguageClient {
	// `any`, as the class this extends declares it.
	// oxlint-disable-next-line typescript/no-explicit-any
	override registerFeature(feature: StaticFeature | DynamicFeature<any>): void {
		if (
			'registrationType' in feature &&
			feature.registrationType.method === 'workspace/executeCommand'
		)
			return;
		super.registerFeature(feature);
	}
}
