const vscode = require('vscode');
const { LanguageClient, TransportKind } = require('vscode-languageclient/node');

let client;

function activate(context) {
  const cfg = vscode.workspace.getConfiguration('nokyma');
  const bin = cfg.get('compilerPath', 'nokymac');
  const lang = cfg.get('diagnosticsLanguage', 'en');

  const serverOptions = {
    command: bin,
    args: ['--lang', lang, 'lsp'],
    transport: TransportKind.stdio
  };

  const clientOptions = {
    documentSelector: [{ scheme: 'file', language: 'nokyma' }]
  };

  client = new LanguageClient('nokymaLsp', 'Nokyma Language Server', serverOptions, clientOptions);
  client.start();

  const runInTerminal = (subcmd) => {
    const editor = vscode.window.activeTextEditor;
    if (!editor) return;
    const file = editor.document.fileName;
    const term = vscode.window.createTerminal(`Nokyma: ${subcmd}`);
    term.show();
    term.sendText(`${bin} --lang ${lang} ${subcmd} "${file}"`);
  };

  context.subscriptions.push(
    vscode.commands.registerCommand('nokyma.runFile', () => runInTerminal('run')),
    vscode.commands.registerCommand('nokyma.testFile', () => runInTerminal('test')),
    vscode.commands.registerCommand('nokyma.formatFile', () => runInTerminal('fmt'))
  );
}

function deactivate() {
  return client ? client.stop() : undefined;
}

module.exports = { activate, deactivate };
