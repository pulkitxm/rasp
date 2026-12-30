import { mkdirSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
const [data, out] = process.argv.slice(2);
let count = 0;
for (const page of ["nextjs", "texts", "routing"]) {
  const loaded = await import(join(data, `${page}.ts`));
  const sections = typeof loaded.sections === "function" ? loaded.sections("", "") : loaded.sections;
  for (const section of sections) for (const block of section.blocks) {
    if (typeof block !== "object" || !block.title || !/\.tsx?$/.test(block.title) || block.title.includes("wrong")) continue;
    const alone = section.title.startsWith("Without");
    const path = join(out, alone ? "plain" : section.title === "Translated paths" ? "paths" : page, block.title);
    mkdirSync(dirname(path), { recursive: true }); writeFileSync(path, block.code + "\n"); count += 1; console.log(path.slice(out.length + 1));
  }
}
console.log(count, "code blocks");
