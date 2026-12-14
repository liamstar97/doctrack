// Starts doctrack-lsp for the languages doctrack indexes and for notes in
// .doctrack/, and adds a status bar count of the notes for the open file.
// Hover, definition, references, code lens and document links come from
// the server; this file only starts it and adds the editor glue.

import * as fs from "fs";
import * as os from "os";
import * as path from "path";
import * as vscode from "vscode";
import {
  ExecuteCommandRequest,
  LanguageClient,
  LanguageClientOptions,
  ServerOptions,
} from "vscode-languageclient/node";

/** Languages whose files doctrack extracts symbols from. */
export const CODE_LANGUAGES = [
  "rust",
  "python",
  "javascript",
  "javascriptreact",
  "typescript",
  "typescriptreact",
  "go",
  "java",
  "c",
  "cpp",
];

/** A note line, as the server's commands take and return it. */
export interface NoteTarget {
  uri: string;
  line: number;
  title: string;
}

/** What the extension returns from activate, for tests and other extensions. */
export interface DoctrackApi {
  client: LanguageClient | undefined;
  ready: Promise<void>;
  notesForFile(uri: vscode.Uri): Promise<NoteTarget[]>;
  /** Opens external links such as obsidian://. Tests replace it. */
  openExternal: (uri: vscode.Uri) => Thenable<boolean>;
}

/** The binary to start: the setting, then PATH, then ~/.local/bin. */
export function serverPath(setting: string | undefined): string {
  if (setting && setting.trim() !== "") {
    return setting.trim();
  }
  const exe = process.platform === "win32" ? "doctrack-lsp.exe" : "doctrack-lsp";
  for (const dir of (process.env.PATH ?? "").split(path.delimiter)) {
    if (dir && fs.existsSync(path.join(dir, exe))) {
      return path.join(dir, exe);
    }
  }
  // install.sh puts the binary here, and an editor started from the dock
  // often has a PATH without it.
  const local = path.join(os.homedir(), ".local", "bin", exe);
  return fs.existsSync(local) ? local : exe;
}

let client: LanguageClient | undefined;

export async function activate(context: vscode.ExtensionContext): Promise<DoctrackApi> {
  const status = vscode.window.createStatusBarItem(vscode.StatusBarAlignment.Right, 100);
  status.command = "doctrack.showNotesForFile";
  context.subscriptions.push(status);

  const api: DoctrackApi = {
    client: undefined,
    ready: Promise.resolve(),
    notesForFile: async () => [],
    openExternal: (uri) => vscode.env.openExternal(uri),
  };

  const start = async () => {
    const command = serverPath(vscode.workspace.getConfiguration("doctrack").get("server.path"));
    const serverOptions: ServerOptions = { command, args: [] };
    const clientOptions: LanguageClientOptions = {
      documentSelector: [
        ...CODE_LANGUAGES.map((language) => ({ scheme: "file", language })),
        { scheme: "file", language: "markdown", pattern: "**/.doctrack/**" },
      ],
      middleware: {
        // The palette runs this command with no arguments. Give the server
        // the open file so it knows which notes to open.
        executeCommand: (cmd, args, next) => {
          if (cmd === "doctrack.openInObsidian" && args.length === 0) {
            const uri = vscode.window.activeTextEditor?.document.uri;
            if (!uri) {
              vscode.window.showInformationMessage("Open a file first.");
              return;
            }
            return next(cmd, [uri.toString()]);
          }
          return next(cmd, args);
        },
        window: {
          showDocument: async (params, token, next) => {
            if (params.external) {
              const ok = await api.openExternal(vscode.Uri.parse(params.uri));
              return { success: ok };
            }
            return next(params, token);
          },
        },
      },
    };
    client = new LanguageClient("doctrack", "doctrack", serverOptions, clientOptions);
    api.client = client;
    api.ready = client.start().catch((err: unknown) => {
      vscode.window.showErrorMessage(
        `doctrack could not start ${command}. Install it with the doctrack installer or set doctrack.server.path. (${err})`,
      );
      throw err;
    });
    await api.ready;
  };

  api.notesForFile = async (uri) => {
    if (!client || !client.isRunning() || uri.scheme !== "file") {
      return [];
    }
    const result = await client.sendRequest(ExecuteCommandRequest.type, {
      command: "doctrack.notesForFile",
      arguments: [uri.toString()],
    });
    return Array.isArray(result) ? (result as NoteTarget[]) : [];
  };

  const refreshStatus = async () => {
    const doc = vscode.window.activeTextEditor?.document;
    if (!doc || doc.uri.scheme !== "file") {
      status.hide();
      return;
    }
    const notes = await api.notesForFile(doc.uri).catch(() => []);
    if (notes.length === 0) {
      status.hide();
      return;
    }
    status.text = `$(book) ${notes.length} ${notes.length === 1 ? "note" : "notes"}`;
    status.tooltip = notes.map((n) => n.title).join("\n");
    status.show();
  };

  context.subscriptions.push(
    vscode.commands.registerCommand("doctrack.showNotesForFile", async () => {
      const uri = vscode.window.activeTextEditor?.document.uri;
      if (!uri) {
        vscode.window.showInformationMessage("Open a file first.");
        return;
      }
      const notes = await api.notesForFile(uri);
      if (notes.length === 0) {
        vscode.window.showInformationMessage("No doctrack note documents this file.");
        return;
      }
      await vscode.commands.executeCommand("doctrack.openNotes", notes);
    }),
    vscode.commands.registerCommand("doctrack.restartServer", async () => {
      await client?.stop();
      await start();
      await refreshStatus();
    }),
    vscode.window.onDidChangeActiveTextEditor(() => void refreshStatus()),
    vscode.workspace.onDidSaveTextDocument(() => void refreshStatus()),
    { dispose: () => void client?.stop() },
  );

  await start().catch(() => undefined);
  await refreshStatus();
  return api;
}

export async function deactivate(): Promise<void> {
  await client?.stop();
}
