import parity from "./fmt-parity.json";

export { parity };

export const prettierOptions: { option: string; support: string }[] = [
  { option: "printWidth", support: "all engines" },
  { option: "tabWidth", support: "all engines" },
  { option: "useTabs", support: "all engines" },
  {
    option: "endOfLine",
    support: "all engines, auto keeps the first line ending found in the file",
  },
  { option: "semi", support: "JS, TS and embedded scripts" },
  {
    option: "singleQuote",
    support: "JS, TS, CSS, JSON5, YAML, Markdown, Python",
  },
  { option: "jsxSingleQuote", support: "JSX, TSX, Astro" },
  { option: "quoteProps", support: "JS, TS, JSON5" },
  {
    option: "trailingComma",
    support:
      "JS, TS, SCSS maps, JSONC, JSON5, YAML flow collections, TOML arrays",
  },
  { option: "bracketSpacing", support: "JS, TS, JSON, YAML, GraphQL" },
  { option: "objectWrap", support: "JS, TS, JSON" },
  { option: "bracketSameLine", support: "JSX, HTML, Vue, Astro, Svelte" },
  { option: "arrowParens", support: "JS, TS" },
  { option: "proseWrap", support: "Markdown, YAML" },
  {
    option: "htmlWhitespaceSensitivity",
    support: "HTML, Vue, Astro, Svelte, Handlebars (only ignore differs)",
  },
  {
    option: "astroCompressHTML",
    support:
      "Astro, as prettier-plugin-astro: jsx, html or none; a Prettier config may also say true for html and false for none. The default follows the project: compressHTML of astro.config, else the astro version in package.json (jsx from 7, html from 3, none before)",
  },
  {
    option: "astroAllowShorthand",
    support:
      "Astro: true writes a={a} as {a}, false writes {a} as a={a}, unset keeps what is written",
  },
  {
    option: "astroSkipFrontmatter",
    support: "Astro, leaves the frontmatter as written",
  },
  { option: "vueIndentScriptAndStyle", support: "Vue script and style blocks" },
  {
    option: "svelteIndentScriptAndStyle",
    support:
      "Svelte script and style blocks, on by default as in prettier-plugin-svelte",
  },
  {
    option: "svelteSortOrder",
    support:
      "Svelte, any order of options, scripts, markup and styles, or none to keep the order of the file",
  },
  {
    option: "svelteAllowShorthand",
    support:
      "Svelte: {src} for src={src}, on by default as in prettier-plugin-svelte; false writes {src} as src={src}",
  },
  {
    option: "embeddedLanguageFormatting",
    support:
      "code in Markdown fences, Python too, HTML, Vue and Handlebars blocks, CSS in JS; TOML in Markdown and Vue is left as written, as Prettier does",
  },
  {
    option: "singleAttributePerLine",
    support: "JSX, HTML, Vue, Astro, Svelte",
  },
  { option: "experimentalOperatorPosition", support: "JS, TS" },
  { option: "experimentalTernaries", support: "JS, TS, JSX" },
  {
    option: "requirePragma",
    support:
      "all engines except plain JSON, which Prettier formats regardless (JSONC, JSON5 and package.json still need the pragma)",
  },
  { option: "insertPragma", support: "not supported, reported and ignored" },
  {
    option: "parser",
    support:
      "picks the formatter for files of its own language, and in overrides for any file that one of the web engines formats (json-stringify for lerna.json, scss for a .css file); mdx formats a file as MDX, glimmer as Handlebars; a file set to lwc, or to svelte when it is not a .svelte file, is left as written with a warning",
  },
  {
    option: "plugins",
    support:
      "not supported, reported and ignored, except prettier-plugin-astro and prettier-plugin-svelte, whose work rasp does itself",
  },
];

export const biomeOptions: { option: string; support: string }[] = [
  {
    option: "indentStyle, indentWidth, lineWidth, lineEnding",
    support: "all languages, Biome's tab default included",
  },
  {
    option: "bracketSpacing, bracketSameLine",
    support: "mapped to the Prettier options",
  },
  {
    option: "attributePosition",
    support: "multiline maps to singleAttributePerLine",
  },
  {
    option: "expand",
    support:
      "auto, always and never, as in Biome; package.json expands by default",
  },
  {
    option: "quoteStyle, jsxQuoteStyle, quoteProperties",
    support: "mapped to singleQuote, jsxSingleQuote and quoteProps",
  },
  {
    option: "trailingCommas, semicolons, arrowParentheses",
    support: "mapped to trailingComma, semi and arrowParens",
  },
  {
    option: "operatorLinebreak",
    support: "mapped to experimentalOperatorPosition",
  },
  {
    option: "whitespaceSensitivity, indentScriptAndStyle",
    support: "mapped to the HTML options",
  },
  {
    option: "enabled per language, includes",
    support: "decide which files are formatted",
  },
  {
    option:
      "css.parser.cssModules, css.parser.tailwindDirectives, css.parser.allowWrongLineComments",
    support: "passed to the Biome CSS parser",
  },
  {
    option: "delimiterSpacing, trailingNewline",
    support: "JavaScript, TypeScript, JSON, CSS and GraphQL, as in Biome",
  },
  {
    option: "useEditorconfig",
    support:
      "off by default, as in Biome; true reads indent_style, indent_size, end_of_line and insert_final_newline from the .editorconfig beside the root Biome config, and one line names a value Biome cannot read",
  },
  {
    option: "files.maxSize",
    support: "a larger file is not formatted, and one line names it",
  },
  {
    option: "formatWithErrors",
    support: "true is reported: rasp never changes a file with a syntax error",
  },
  {
    option: "html.formatter.enabled",
    support:
      "true is reported: rasp formats HTML in the style of Prettier; of a Vue, Svelte or Astro file, only the first script is formatted, as in Biome without experimentalFullSupportEnabled",
  },
  {
    option: "selfCloseVoidElements and anything else",
    support: "reported and ignored",
  },
];
