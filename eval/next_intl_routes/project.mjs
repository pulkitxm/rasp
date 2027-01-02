import { cpSync, mkdirSync, readdirSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { settingsText } from "./settings.mjs";

const templates = resolve(
  import.meta.dirname,
  "../../src/i18n/generate/templates",
);
const small = {
  "root-locale.ts":
    "export async function rootLocale(): Promise<string | undefined> {\n  return undefined;\n}\n",
  "texts.ts":
    'export interface Texts {\n  "home.title": {};\n}\nexport interface Tree {\n  home: { title: string };\n}\nexport type KnownNamespace = "home";\n',
  "client-texts.ts":
    'export type Scope = "";\nexport const clientTexts: { readonly [scope in Scope]: readonly string[] } = { "": ["home.title"] };\n',
};

export function writeProject(folder, routing, keys = "strict") {
  mkdirSync(join(folder, "messages"), { recursive: true });
  for (const name of readdirSync(templates)) {
    if (/^(keys-|root-locale|entry)/.test(name)) continue;
    cpSync(join(templates, name), join(folder, name));
  }
  cpSync(join(templates, `keys-${keys}.ts`), join(folder, "keys.ts"));
  for (const [name, text] of Object.entries(small))
    writeFileSync(join(folder, name), text);
  writeFileSync(join(folder, "settings.ts"), settingsText(routing));
  const loaders = routing.locales.map(
    (locale) =>
      `  ${JSON.stringify(locale)}: async () => ({ default: { "home.title": "Home" } }),\n`,
  );
  writeFileSync(
    join(folder, "messages/index.ts"),
    `import type { Messages } from "../format";\nimport type { Locale } from "../settings";\n\nexport const load: { readonly [locale in Locale]: () => Promise<{ default: Messages }> } = {\n${loaders.join("")}};\n`,
  );
}
