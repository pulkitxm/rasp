import { readFileSync, writeFileSync } from "node:fs";
import { lint } from "markdownlint/sync";
const [, , list, config, out] = process.argv;
const files = readFileSync(list, "utf8").trim().split("\n");
const settings = JSON.parse(readFileSync(config, "utf8"));
const lines = [];
const started = Date.now();
for (const file of files) {
  const text = readFileSync(file, "utf8");
  let found;
  try {
    found = lint({ strings: { text }, config: settings }).text;
  } catch {
    lines.push([file, 0, "FAILED"].join("\t"));
    continue;
  }
  for (const one of found) {
    const detail = [one.errorDetail, one.errorContext].filter(Boolean).join(" ").replace(/[\n\t\r]/g, " ");
    lines.push([file, one.lineNumber, one.ruleNames[0], one.errorRange?.[0] ?? "", detail].join("\t"));
  }
}
writeFileSync(out, lines.join("\n") + "\n");
console.log(files.length, "files", lines.length, "findings", Date.now() - started, "ms");
