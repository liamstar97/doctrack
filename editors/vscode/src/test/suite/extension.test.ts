// Runs inside the test copy of VS Code against the fixture project.

import * as assert from "assert";
import * as path from "path";
import * as vscode from "vscode";
import type { DoctrackApi } from "../../extension";

const root = process.env.DOCTRACK_FIXTURE ?? "";
const lib = vscode.Uri.file(path.join(root, "src/lib.rs"));
const store = vscode.Uri.file(path.join(root, ".doctrack/components/store.md"));

function hoverText(hovers: vscode.Hover[]): string {
  return hovers
    .flatMap((h) => h.contents)
    .map((c) => (typeof c === "string" ? c : "value" in c ? c.value : ""))
    .join("\n");
}

/** Retries a provider call until the server has indexed the project. */
async function until<T>(get: () => Thenable<T>, ok: (v: T) => boolean): Promise<T> {
  let last: T | undefined;
  for (let i = 0; i < 50; i++) {
    last = await get();
    if (ok(last)) {
      return last;
    }
    await new Promise((r) => setTimeout(r, 200));
  }
  return last as T;
}

describe("doctrack extension", function () {
  let api: DoctrackApi;

  before(async function () {
    const ext = vscode.extensions.getExtension<DoctrackApi>("imminent-latency.doctrack");
    assert.ok(ext, "extension is installed");
    api = await ext.activate();
    await api.ready;
    await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(lib));
  });

  it("shows the notes that name a symbol on hover", async function () {
    const hovers = await until(
      () => vscode.commands.executeCommand<vscode.Hover[]>("vscode.executeHoverProvider", lib, new vscode.Position(12, 8)),
      (h) => hoverText(h).includes("Store"),
    );
    const text = hoverText(hovers);
    assert.ok(text.includes("Store"), text);
    assert.ok(text.includes("Other"), text);
  });

  it("goes from a code ref in a note to the code", async function () {
    await vscode.workspace.openTextDocument(store);
    const defs = await until(
      () =>
        vscode.commands.executeCommand<(vscode.Location | vscode.LocationLink)[]>(
          "vscode.executeDefinitionProvider",
          store,
          new vscode.Position(15, 4),
        ),
      (d) => d.length > 0,
    );
    const first = defs[0];
    const uri = "targetUri" in first ? first.targetUri : first.uri;
    const range = "targetRange" in first ? first.targetRange : first.range;
    assert.strictEqual(uri.fsPath, lib.fsPath);
    assert.strictEqual(range.start.line, 12);
  });

  it("puts a code lens with the note count on a documented symbol", async function () {
    const lenses = await until(
      () => vscode.commands.executeCommand<vscode.CodeLens[]>("vscode.executeCodeLensProvider", lib, 10),
      (l) => l.some((x) => x.range.start.line === 12),
    );
    const helper = lenses.find((l) => l.range.start.line === 12);
    assert.strictEqual(helper?.command?.title, "2 notes");
    assert.strictEqual(helper?.command?.command, "doctrack.openNotes");
    assert.ok(!lenses.some((l) => l.range.start.line === 16), "undocumented has no lens");
  });

  it("counts the notes for the open file", async function () {
    const notes = await api.notesForFile(lib);
    assert.deepStrictEqual(
      notes.map((n) => n.title).sort(),
      ["Other", "Store"],
    );
  });

  it("opens the notes for the open file in Obsidian", async function () {
    const opened: string[] = [];
    api.openExternal = async (uri) => {
      opened.push(uri.toString(true));
      return true;
    };
    // Two notes document lib.rs, so the server asks which one. Pick the
    // first item the quick pick offers.
    const realShow = vscode.window.showInformationMessage;
    (vscode.window as { showInformationMessage: unknown }).showInformationMessage = async (
      _message: string,
      ...items: unknown[]
    ) => items.find((i) => typeof i === "object" && i !== null && "title" in i);
    try {
      await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(lib));
      const result = await vscode.commands.executeCommand("doctrack.openInObsidian");
      assert.strictEqual(result, true);
    } finally {
      (vscode.window as { showInformationMessage: unknown }).showInformationMessage = realShow;
    }
    assert.strictEqual(opened.length, 1, opened.join("\n"));
    assert.ok(opened[0].startsWith("obsidian://open?path="), opened[0]);
    assert.ok(opened[0].includes(".doctrack/components/store.md"), opened[0]);
  });
});
