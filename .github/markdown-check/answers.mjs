import { readFileSync, writeFileSync } from "node:fs";
import { lint } from "markdownlint/sync";
const cases = JSON.parse(readFileSync("cases.json", "utf8"));
const answers = cases.map(({ config, text }) => {
  const found = lint({ strings: { text }, config: structuredClone(config) }).text;
  const rows = found.map((one) => `${one.lineNumber}:${one.errorRange?.[0] ?? ""} ${one.ruleNames[0]}`);
  return { config, text, found: rows };
});
writeFileSync(process.argv[2], `${JSON.stringify(answers, null, 2)}\n`);
