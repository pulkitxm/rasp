import { readFileSync } from "node:fs";
import { parse } from "./node_modules/markdownlint/lib/micromark-parse.mjs";
const show = (tokens, depth) => {
  for (const one of tokens) {
    console.log("  ".repeat(depth) + one.type, `${one.startLine}:${one.startColumn}-${one.endLine}:${one.endColumn}`);
    show(one.children, depth + 1);
  }
};
show(parse(readFileSync(process.argv[2], "utf8")), 0);
