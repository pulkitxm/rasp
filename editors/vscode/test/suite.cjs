const assert = require("node:assert/strict");
const { chmod, readdir, readFile, writeFile } = require("node:fs/promises");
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

const settings = () => vscode.workspace.getConfiguration("rasp");

const set = (name, value) =>
  settings().update(name, value, vscode.ConfigurationTarget.Workspace);

const program = async (name, text) => {
  const file = path.join(process.env.HOME_OF_TEST, name);
  await writeFile(file, `#!/bin/sh\n${text}\n`);
  await chmod(file, 0o755);
  return file;
};

async function written() {
  const logs = path.join(process.env.HOME_OF_TEST, "user", "logs");
  const files = await readdir(logs, { recursive: true });
  const own = files.filter((name) => path.basename(name) === "rasp.log");
  const texts = own.map((name) => readFile(path.join(logs, name), "utf8"));
  return (await Promise.all(texts)).join("");
}

const unused = (document) =>
  rules(document.uri).filter((rule) => rule === "ruff/F401").length;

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
    await set("path", path.join(__dirname, "missing"));
    await until("no findings", () => rules(document.uri).length === 0);
    await set("path", process.env.RASP);
    await until("F401 again", () => rules(document.uri).includes("ruff/F401"));
  },
  async "saving fixes and formats"() {
    const document = await open("main.py");
    const editor = vscode.workspace.getConfiguration("editor");
    const target = vscode.ConfigurationTarget.Workspace;
    await editor.update("defaultFormatter", "pulkitxm.rasp-lsp", target);
    await editor.update("formatOnSave", true, target);
    const onSave = { "source.fixAll.rasp": "explicit" };
    await editor.update("codeActionsOnSave", onSave, target);
    await until("a formatted file", async () => {
      const now = Date.now();
      await replace(document, `import os\nx = {  'a':${now} }\n`);
      assert.ok(await document.save());
      const saved = await readFile(document.uri.fsPath, "utf8");
      return saved === `x = {"a": ${now}}\n`;
    });
    await replace(document, "def f(:\n  x\n");
    assert.ok(await document.save());
    assert.equal(await readFile(document.uri.fsPath, "utf8"), "def f(:\n  x\n");
    await editor.update("formatOnSave", undefined, target);
    await editor.update("codeActionsOnSave", undefined, target);
  },
  async "a server that is killed comes back"() {
    const document = await open("main.py");
    const file = path.join(process.env.HOME_OF_TEST, "number");
    const counted = await program(
      "counted",
      `echo $$ > '${file}'\nexec '${process.env.RASP}' "$@"`,
    );
    await replace(document, "import os\n");
    await set("path", counted);
    const running = () =>
      readFile(file, "utf8").then(
        (text) => Number(text),
        () => 0,
      );
    const first = await until("the first server", running);
    await until("F401", () => unused(document) === 1);
    process.kill(first, "SIGKILL");
    await until("another server", async () => (await running()) !== first);
    await replace(document, "import os\nimport sys\n");
    await until("both", () => unused(document) === 2);
    await set("path", process.env.RASP);
  },
  async "the messages are in the log only while they are asked for"() {
    const document = await open("main.py");
    const count = async () =>
      (await written()).split("textDocument/didChange").length - 1;
    await replace(document, "import os  \n");
    await until("F401", () => unused(document) === 1);
    assert.equal(await count(), 0);
    await set("trace.server", "messages");
    await until("a message in the log", async () => {
      await replace(document, `import os  # ${Date.now()}\n`);
      return (await count()) > 0;
    });
    assert.ok(!(await written()).includes('"contentChanges"'));
    await set("trace.server", "verbose");
    await until("a whole message in the log", async () => {
      await replace(document, `import os  # ${Date.now()}\n`);
      return (await written()).includes('"contentChanges"');
    });
    await set("trace.server", undefined);
    await vscode.commands.executeCommand("rasp.showLog");
  },
  async "a program that never answers can be replaced"() {
    const document = await open("main.py");
    await set("path", await program("silent", "exec sleep 600"));
    await until("no findings", () => rules(document.uri).length === 0);
    await set("path", process.env.RASP);
    await until("F401 again", () => unused(document) === 1);
  },
  async "a program that fails at first is started once more and not twice"() {
    const document = await open("main.py");
    const mark = path.join(process.env.HOME_OF_TEST, "was here");
    const flaky = await program(
      "flaky",
      `[ -e '${mark}' ] || { : > '${mark}'; exit 1; }\nexec '${process.env.RASP}' "$@"`,
    );
    await set("path", flaky);
    await until("the first start", () =>
      readFile(mark).then(
        () => true,
        () => false,
      ),
    );
    await vscode.commands.executeCommand("rasp.restart");
    await until("F401", () => unused(document) > 0);
    await new Promise((resolve) => setTimeout(resolve, 2000));
    assert.equal(unused(document), 1);
    await set("path", process.env.RASP);
  },
};

exports.run = async () => {
  for (const [name, step] of Object.entries(steps)) {
    await step();
    process.stdout.write(`ok: ${name}\n`);
  }
};
