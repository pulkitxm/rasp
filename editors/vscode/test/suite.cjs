const assert = require("node:assert/strict");
const path = require("node:path");
const vscode = require("vscode");

const PATIENCE = 60_000;
const options = { tabSize: 4, insertSpaces: true };

const file = (name) =>
  vscode.Uri.joinPath(vscode.workspace.workspaceFolders[0].uri, name);

const rules = (uri) =>
  vscode.languages
    .getDiagnostics(uri)
    .filter((item) => item.source === "rasp")
    .map((item) => item.code);

async function until(what, ready) {
  const end = Date.now() + PATIENCE;
  while (Date.now() < end) {
    const value = await ready();
    if (value) {
      return value;
    }
    await new Promise((resolve) => setTimeout(resolve, 50));
  }
  throw new Error(`waited too long for ${what}`);
}

async function open(name) {
  const document = await vscode.workspace.openTextDocument(file(name));
  await vscode.window.showTextDocument(document);
  return document;
}

async function replace(document, text) {
  const edit = new vscode.WorkspaceEdit();
  const end = document.lineAt(document.lineCount - 1).range.end;
  edit.replace(
    document.uri,
    new vscode.Range(0, 0, end.line, end.character),
    text,
  );
  assert.ok(await vscode.workspace.applyEdit(edit));
}

async function actions(document, kind) {
  try {
    return await vscode.commands.executeCommand(
      "vscode.executeCodeActionProvider",
      document.uri,
      new vscode.Range(0, 0, document.lineCount, 0),
      kind,
      10,
    );
  } catch (error) {
    if (error.message === "Canceled") {
      return [];
    }
    throw error;
  }
}

const steps = {
  async "findings appear and follow the unsaved text"() {
    const document = await open("main.py");
    await until("F401", () => rules(document.uri).includes("ruff/F401"));
    await replace(document, "x = 1\n");
    await until("no F401", () => !rules(document.uri).includes("ruff/F401"));
    assert.ok(document.isDirty);
    await replace(document, "import os\nx = {  'a':1 }\n");
    await until("F401 again", () => rules(document.uri).includes("ruff/F401"));
  },
  async "a document is formatted"() {
    const document = await open("main.py");
    const edits = await vscode.commands.executeCommand(
      "vscode.executeFormatDocumentProvider",
      document.uri,
      options,
    );
    const edit = new vscode.WorkspaceEdit();
    edit.set(document.uri, edits);
    assert.ok(await vscode.workspace.applyEdit(edit));
    assert.ok(
      document.getText().includes('x = {"a": 1}\n'),
      document.getText(),
    );
  },
  async "a quick fix is applied"() {
    const document = await open("main.py");
    const fix = await until("a quick fix", async () => {
      const found = await actions(document, "quickfix");
      return found.find((item) => item.title.includes("ruff/F401"));
    });
    assert.ok(await vscode.workspace.applyEdit(fix.edit));
    assert.ok(!document.getText().includes("import os"), document.getText());
  },
  async "fix all is applied"() {
    const document = await open("app.ts");
    const [all] = await until("fix all", async () => {
      const found = await actions(document, "source.fixAll.rasp");
      return found.length > 0 && found;
    });
    assert.ok(await vscode.workspace.applyEdit(all.edit));
    assert.equal(document.getText(), "export const a = 1;\n");
  },
  async "a config change on disk is picked up"() {
    const document = await open("main.py");
    await replace(document, "import os\n");
    await until("F401", () => rules(document.uri).includes("ruff/F401"));
    const config = Buffer.from('[lint]\nignore = ["F401"]\n');
    await vscode.workspace.fs.writeFile(file("ruff.toml"), config);
    await until("no F401", () => !rules(document.uri).includes("ruff/F401"));
    await vscode.workspace.fs.delete(file("ruff.toml"));
    await until("F401 again", () => rules(document.uri).includes("ruff/F401"));
  },
  async "a restart and a wrong path recover"() {
    const document = await open("main.py");
    await vscode.commands.executeCommand("rasp.restart");
    await until("F401", () => rules(document.uri).includes("ruff/F401"));
    const settings = vscode.workspace.getConfiguration("rasp");
    const target = vscode.ConfigurationTarget.Workspace;
    await settings.update("path", path.join(__dirname, "missing"), target);
    await until("no findings", () => rules(document.uri).length === 0);
    await settings.update("path", process.env.RASP, target);
    await until("F401 again", () => rules(document.uri).includes("ruff/F401"));
  },
};

exports.run = async () => {
  for (const [name, step] of Object.entries(steps)) {
    await step();
    process.stdout.write(`ok: ${name}\n`);
  }
};
