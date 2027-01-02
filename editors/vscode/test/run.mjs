import { mkdtemp, mkdir, realpath, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { runTests } from "@vscode/test-electron";

const here = path.dirname(fileURLToPath(import.meta.url));
const extension = path.dirname(here);
const binary = process.platform === "win32" ? "rasp.exe" : "rasp";
const rasp = path.resolve(
  process.env.RASP ?? path.join(extension, "../../target/debug", binary),
);
const home = await realpath(await mkdtemp(path.join(tmpdir(), "rasp-")));
const project = path.join(home, "a project");
const files = {
  ".vscode/settings.json": JSON.stringify({ "rasp.path": rasp }),
  "rasp.toml": "",
  "main.py": "import os\nx = {  'a':1 }\n",
  "app.ts": "export const a = 1;   \n",
};
for (const [name, text] of Object.entries(files)) {
  const file = path.join(project, name);
  await mkdir(path.dirname(file), { recursive: true });
  await writeFile(file, text);
}
try {
  await runTests({
    extensionDevelopmentPath: extension,
    extensionTestsPath: path.join(here, "suite.cjs"),
    extensionTestsEnv: { RASP: rasp, HOME_OF_TEST: home },
    launchArgs: [
      project,
      "--disable-extensions",
      "--disable-workspace-trust",
      "--no-sandbox",
      "--user-data-dir",
      path.join(home, "user"),
    ],
  });
} finally {
  await rm(home, { recursive: true, force: true, maxRetries: 5 });
}
