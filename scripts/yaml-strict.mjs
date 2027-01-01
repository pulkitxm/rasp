import { spawnSync } from "node:child_process";
import { mkdirSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { join } from "node:path";

const [rasp, packages, work, ...folders] = process.argv.slice(2);
const { isAlias, isNode, parseAllDocuments, visit } = createRequire(join(packages, "index.js"))("yaml");

const MADE_UP = [
  "a: 1\n",
  "",
  "# nothing\n",
  "---\n",
  "---\n---\n",
  "a: 1\n---\n",
  "a: 1\n...\n",
  "a: 1\n...\n---\nb: 1\n",
  "a: 1\na: 2\n",
  "a: 1\n\"a\": 2\n",
  "1: a\n\"1\": b\n",
  "1: a\n0x1: b\n",
  "1: a\n1.0: b\n",
  "~: a\nnull: b\n",
  "true: a\nTrue: b\n",
  "? [a]\n: 1\n? [a]\n: 2\n",
  "<<: {a: 1}\n<<: {b: 1}\n",
  "a: &x 1\n",
  "a: *x\n",
  "a: &x 1\nb: *x\n",
  "a: !b c\n",
  "a: !!b c\n",
  "a: !!binary aGk=\n",
  "a: !!set {b}\n",
  "a: !!omap [b: 1]\n",
  "a: !!timestamp 2027-01-01\n",
  "a: !!str 1\n",
  "a: !!int b\n",
  "a: !!float 1\n",
  "a: !!bool b\n",
  "a: !!null b\n",
  "a: !!map [1]\n",
  "a: ! b\n",
  "a: !e!b c\n",
  "%TAG !e! tag:example.com,2027:\n---\na: !e!b c\n",
  "%YAML 1.1\n---\na: 1\n",
  "%YAML 1.2\n---\na: 1\n",
  "%YAML 1.3\n---\na: 1\n",
  "%YAML 2.0\n---\na: 1\n",
  "%YAML\n---\na: 1\n",
  "%SHOP\n---\na: 1\n",
  "a: b: c\n",
  "a:\n\tb: 1\n",
  "a:\n  - b\n -c\n",
  "a: \"b\\q\"\n",
  "a: \"b\n",
  "a: 'b\nc'\n",
  "a: [1, 2\n",
  "a: [1,, 2]\n",
  "a: {b: 1, c}\n",
  "a: @b\n",
  "a: `b`\n",
  "a: %b\n",
  "a: b #c\n",
  "a: \"b\"#c\n",
  "a: |\n  b\n c\n",
  "a: |3\n  b\n",
  "a: >-\n  b\n",
  "a:b\n",
  "- a\nb: 1\n",
  "a: 1\n- b\n",
  "a: 1\n b: 2\n",
  "a:\n  b: 1\n c: 2\n",
  "a\nb: 1\n",
  "{a: 1}: b\n",
  "{a: 1}}\n",
  "\ufeffa: 1\n",
  "a: \u0007\n",
  "a: {b: 1}\nc: {b: 1, b: 2}\n",
  "key: [a\n]\n",
  "key: {\na: 1\n}\n",
];

const refuses = (source) => {
  const documents = parseAllDocuments(source, { uniqueKeys: true, strict: true, version: "1.2" });
  const reasons = documents.flatMap((document) =>
    [...document.errors, ...document.warnings].map((error) => error.code),
  );
  for (const document of documents) {
    visit(document, (_, node) => {
      if (isAlias(node) || (isNode(node) && "anchor" in node && node.anchor)) {
        reasons.push("ANCHOR_OR_ALIAS");
      }
    });
  }
  if (documents.length !== 1) {
    reasons.push("DOCUMENTS");
  }
  return reasons;
};

const yamlFiles = (folder) =>
  readdirSync(folder, { recursive: true, withFileTypes: true })
    .filter((entry) => entry.isFile() && /\.ya?ml$/.test(entry.name))
    .map((entry) => join(entry.parentPath, entry.name));

const sources = MADE_UP.map((text, index) => [`made-up-${index}`, text]);
for (const folder of folders) {
  for (const file of yamlFiles(folder)) {
    sources.push([file.slice(folder.length + 1), readFileSync(file, "utf8")]);
  }
}

mkdirSync(work, { recursive: true });
const rules = ["no-anchors", "no-aliases", "one-document", "unknown-tags", "unknown-directives"];
writeFileSync(
  join(work, "rasp.toml"),
  `[lint.yaml.rules]\n${rules.map((rule) => `${rule} = "error"\n`).join("")}duplicate-keys = { merge_keys = true }\n`,
);
sources.forEach(([, text], index) => {
  writeFileSync(join(work, `${index}.yaml`), text);
});
const run = spawnSync(rasp, ["lint", "--format", "json"], {
  cwd: work,
  encoding: "utf8",
  maxBuffer: 1 << 30,
});
const report = JSON.parse(run.stdout);
const found = Map.groupBy(report.diagnostics, (item) => item.path);
const skipped = new Map(report.skipped.map((item) => [item.path, item.reason]));

let same = 0;
const differences = [];
sources.forEach(([name, text], index) => {
  const path = `${index}.yaml`;
  const theirs = refuses(text);
  const ours = (found.get(path) ?? []).map((item) => `${item.rule}:${item.line}:${item.column}`);
  if (theirs.length > 0 === ours.length > 0 && !skipped.has(path)) {
    same += 1;
    return;
  }
  const start = name.startsWith("made-up") ? ` ${JSON.stringify(text)}` : "";
  differences.push(
    `${name}${start}\n  yaml: ${[...new Set(theirs)].join(", ") || "accepts"}\n  rasp: ${ours.slice(0, 5).join(", ") || skipped.get(path) || "accepts"}`,
  );
});
console.log(`${sources.length} files, ${same} with the same verdict, ${differences.length} different`);
console.log(differences.join("\n"));
