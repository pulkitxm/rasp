import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { createInterface } from "node:readline";

const ts = createRequire(process.env.FIX_SAFETY_TYPESCRIPT)("typescript");

function digest(path) {
  const text = readFileSync(path, "utf8");
  const file = ts.createSourceFile(path, text, ts.ScriptTarget.Latest, true);
  if (file.parseDiagnostics.length > 0) {
    return "invalid";
  }
  const hash = createHash("sha256");
  const visit = (node) => {
    const children = node.getChildren(file);
    if (children.length > 0 || node.kind >= ts.SyntaxKind.FirstNode) {
      hash.update(`(${node.kind}`);
      children.forEach(visit);
      hash.update(")");
    } else {
      hash.update(
        `${node.kind}:${node.kind === ts.SyntaxKind.JsxText ? node.text.trim() : node.getText(file)};`,
      );
    }
  };
  file.statements.forEach(visit);
  return hash.digest("hex");
}

for await (const path of createInterface({ input: process.stdin })) {
  let line = "invalid";
  try {
    line = digest(path);
  } catch {
    line = "invalid";
  }
  process.stdout.write(`${line}\n`);
}
