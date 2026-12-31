import { readFileSync } from "node:fs";
import { createRequire } from "node:module";

const ts = createRequire(import.meta.url)(process.argv[2]);

const kinds = {
  jsx: ts.ScriptKind.JSX,
  js: ts.ScriptKind.JSX,
  mjs: ts.ScriptKind.JSX,
  cjs: ts.ScriptKind.JSX,
  tsx: ts.ScriptKind.TSX,
};

function comments(name, text) {
  const kind = kinds[name.split(".").pop()] ?? ts.ScriptKind.TS;
  const file = ts.createSourceFile(
    name,
    text,
    ts.ScriptTarget.Latest,
    true,
    kind,
  );
  if (file.parseDiagnostics.length > 0) return null;
  const found = new Map();
  const take = (ranges) => {
    for (const range of ranges ?? [])
      found.set(range.pos, text.slice(range.pos, range.end));
  };
  const pending = [file];
  while (pending.length > 0) {
    const node = pending.pop();
    if (node.kind !== ts.SyntaxKind.JsxText) {
      take(ts.getLeadingCommentRanges(text, node.getFullStart()));
      take(ts.getTrailingCommentRanges(text, node.getEnd()));
    }
    pending.push(...node.getChildren(file));
  }
  return [...found.values()];
}

const pairs = JSON.parse(readFileSync(0, "utf8"));
process.stdout.write(
  JSON.stringify(
    pairs.map(([name, old, next]) => [
      comments(name, old),
      comments(name, next),
    ]),
  ),
);
