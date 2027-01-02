import { readFileSync } from "node:fs";
import { createInterface } from "node:readline";
import { transform as astro } from "@astrojs/compiler";
import { compile as mdx } from "@mdx-js/mdx";
import swc from "@swc/core";
import * as vue from "@vue/compiler-sfc";
import * as csstree from "css-tree";
import flow from "flow-parser";
import less from "less";
import MarkdownIt from "markdown-it";
import footnotes from "markdown-it-footnote";
import { parse as parseHtml } from "parse5";
import * as sass from "sass";
import { scss as sassParser } from "sass-parser";
import { compile as svelte } from "svelte/compiler";

const DROPPED = new Set(["span", "ctxt", "raw", "hasEscape", "cooked"]);
const UNWRAPPED = new Set(["ParenthesisExpression", "TsParenthesizedType"]);
const oneSpace = (text) => text.replace(/\s+/g, " ").trim();
const noSpace = (text) => text.replace(/\s+/g, "");

function jsxText(text) {
  const lines = text.split(/\r?\n/);
  return lines
    .map((line, at) => (at === 0 ? line : line.replace(/^[ \t]+/, "")))
    .map((line, at) =>
      at === lines.length - 1 ? line : line.replace(/[ \t]+$/, ""),
    )
    .filter((line) => line !== "")
    .join(" ");
}

function jsxChildren(children) {
  const kept = [];
  for (const child of children) {
    const isText = child.type === "JSXText";
    const isSpace =
      child.type === "JSXExpressionContainer" &&
      child.expression.type === "StringLiteral" &&
      /^ +$/.test(child.expression.value);
    const isEmpty =
      child.type === "JSXExpressionContainer" &&
      child.expression.type === "JSXEmptyExpression";
    if (isEmpty) continue;
    if (!isText && !isSpace) {
      kept.push(child);
      continue;
    }
    const text = isSpace ? child.expression.value : jsxText(child.value);
    const last = kept.at(-1);
    if (last?.type === "JSXText") last.value += text;
    else if (text) kept.push({ type: "JSXText", value: text });
  }
  return kept;
}

function chained(node) {
  const { operator } = node;
  const parts = [];
  const visit = (side) => {
    let inner = side;
    while (inner.type === "ParenthesisExpression") inner = inner.expression;
    if (inner.type === "BinaryExpression" && inner.operator === operator) {
      visit(inner.left);
      visit(inner.right);
    } else parts.push(plain(inner));
  };
  visit(node);
  return { type: "Chain", operator, parts };
}

function plain(node) {
  if (Array.isArray(node)) {
    return node.filter((item) => item?.type !== "EmptyStatement").map(plain);
  }
  if (node === null || typeof node !== "object") return node;
  if (UNWRAPPED.has(node.type))
    return plain(node.expression ?? node.typeAnnotation);
  if (node.type === "TemplateElement") {
    return { type: node.type, raw: oneSpace(node.raw ?? "") };
  }
  if (
    (node.type === "TsUnionType" || node.type === "TsIntersectionType") &&
    node.types.length === 1
  ) {
    return plain(node.types[0]);
  }
  if (node.type === "RegExpLiteral") {
    return { ...node, span: 0, flags: [...node.flags].sort().join("") };
  }
  if (
    node.type === "BinaryExpression" &&
    /^(?:&&|\|\||\?\?)$/.test(node.operator)
  ) {
    return chained(node);
  }
  if (node.type === "NewExpression" && !node.arguments) {
    return plain({ ...node, arguments: [] });
  }
  if (node.type === "BigIntLiteral")
    return { type: node.type, value: String(node.value) };
  const result = {};
  for (const [key, value] of Object.entries(node)) {
    if (DROPPED.has(key)) continue;
    if (value && value.start !== undefined && Object.keys(value).length === 2) {
      result[key] = true;
      continue;
    }
    if (key === "children" && node.type?.startsWith("JSX")) {
      result[key] = plain(jsxChildren(value));
    } else if (
      (key === "key" || key === "id") &&
      (value?.type === "StringLiteral" || value?.type === "NumericLiteral")
    ) {
      result[key] = { type: "Name", value: String(value.value) };
    } else if (key === "key" && value?.type === "Identifier") {
      result[key] = { type: "Name", value: value.value };
    } else if (
      node.type === "JSXAttribute" &&
      key === "value" &&
      value?.type === "JSXExpressionContainer" &&
      value.expression.type === "StringLiteral"
    ) {
      result[key] = plain(value.expression);
    } else if (key === "body" && node.type === "ClassDeclaration") {
      result[key] = plain(value);
    } else {
      result[key] = plain(value);
    }
  }
  return result;
}

const FLOW_DROPPED = new Set([
  "loc",
  "range",
  "comments",
  "errors",
  "tokens",
  "raw",
  "trailingComma",
  "interpreter",
]);

function flowPlain(node) {
  if (Array.isArray(node)) {
    return node
      .filter((item) => item?.type !== "EmptyStatement")
      .map(flowPlain);
  }
  if (node === null || typeof node !== "object") return node;
  if (node.type === "TemplateElement") return oneSpace(node.value.raw);
  if (node.type === "Literal") {
    return (
      node.regex ?? {
        type: "Literal",
        value: String(node.value),
        of: typeof node.value,
      }
    );
  }
  const result = {};
  for (const [key, value] of Object.entries(node)) {
    if (FLOW_DROPPED.has(key)) continue;
    const isName = key === "key" && !node.computed && value;
    if (isName) result[key] = value.name ?? String(value.value);
    else if (key === "children" && node.type.startsWith("JSX")) {
      result[key] = flowPlain(
        jsxChildren(
          value.map((child) =>
            child.type === "JSXExpressionContainer" &&
            typeof child.expression.value === "string"
              ? {
                  ...child,
                  expression: {
                    type: "StringLiteral",
                    value: child.expression.value,
                  },
                }
              : child,
          ),
        ),
      );
    } else result[key] = flowPlain(value);
  }
  return result;
}

function flowTree(code) {
  const tree = flow.parse(code, {
    types: true,
    enums: true,
    components: true,
    match: true,
  });
  if (tree.errors.length) throw new Error(tree.errors[0].message);
  return JSON.stringify(flowPlain(tree));
}

function javascript(code, extension) {
  if (/@flow\b/.test(code.slice(0, 2000))) return flowTree(code);
  try {
    return script(code, extension);
  } catch (error) {
    try {
      return flowTree(code);
    } catch {
      throw error;
    }
  }
}

const jsTree = (code, syntax) =>
  JSON.stringify(plain(swc.parseSync(code, { target: "esnext", ...syntax })));

function script(code, extension = "ts") {
  const isTyped = /^[mc]?tsx?$/.test(extension);
  const typed = (tsx) => ({ syntax: "typescript", tsx, decorators: true });
  if (isTyped) return jsTree(code, typed(extension.endsWith("x")));
  const syntax = {
    syntax: "ecmascript",
    jsx: true,
    decorators: true,
    exportDefaultFrom: true,
    importAttributes: true,
    allowReturnOutsideFunction: true,
  };
  return jsTree(code, syntax);
}

function anyScript(code) {
  for (const extension of ["js", "ts"]) {
    try {
      return script(code, extension);
    } catch {
      continue;
    }
  }
  return noSpace(code);
}

const number = (text) =>
  text.replace(
    /(?<![\w.#-])([+-]?)(\d+(?:\.\d+)?|\.\d+)(e[+-]?\d+)?/gi,
    (_, sign, digits, power) =>
      `${sign === "-" ? "-" : ""}${Number(digits)}${(power ?? "").replace("+", "").toLowerCase()}`,
  );
const INNER = { '"': "\u0001", "'": "\u0002" };
const sameQuotes = (text) =>
  text.replace(
    /"((?:\\[\s\S]|[^"\\])*)"|'((?:\\[\s\S]|[^'\\])*)'|\\[\s\S]/g,
    (whole, double, single) => {
      const inner = double ?? single;
      if (inner === undefined) return whole;
      return `'${inner.replace(/\\?(["'])/g, (_, quote) => INNER[quote])}'`;
    },
  );
const styleText = (text) =>
  number(sameQuotes(text.trim().toLowerCase()))
    .replace(/\\\r?\n/g, "")
    .replace(/\s+/g, " ")
    .replace(/ ?([{}();,:>~+^*/=|!'[\]]) ?/g, "$1")
    .replace(/[;,]+(?=[;})]|$)/g, "")
    .replace(/};/g, "}")
    .replace(
      /([~|^$*]?=)'([^'\]\s]+)' ?([is]?)\]/g,
      (_, sign, value, flag) => `${sign}${value}${flag && ` ${flag}`}]`,
    );

function css(text) {
  const problems = [];
  const tree = csstree.parse(text, {
    parseCustomProperty: false,
    parseAtrulePrelude: false,
    parseValue: false,
    parseRulePrelude: false,
    onParseError: (error) => problems.push(error),
  });
  if (problems.length) throw new Error(problems[0].message);
  csstree.walk(tree, ({ type, prelude }) => {
    if (type === "Rule" && /:\s*\/\*/.test(prelude.value)) {
      throw new Error("a comment between a colon and its name");
    }
  });
  return styleText(csstree.generate(tree));
}

const withoutComments = (text) =>
  text.replace(
    /("(?:\\[\s\S]|[^"\\\n])*"|'(?:\\[\s\S]|[^'\\\n])*'|url\([^)'"]*\))|\/\*[\s\S]*?\*\/|\/\/[^\n]*/g,
    (_, kept) => kept ?? " ",
  );

function scss(text) {
  try {
    const { css: result } = sass.compileString(text, {
      style: "compressed",
      logger: sass.Logger.silent,
    });
    return `compiled ${styleText(result)}`;
  } catch {
    sassParser.parse(text);
    return `read ${styleText(withoutComments(text))}`;
  }
}

async function lessStyle(text) {
  const options = { javascriptEnabled: false, math: 0, compress: false };
  try {
    const { css: result } = await less.render(text, options);
    return `compiled ${styleText(withoutComments(result))}`;
  } catch {
    await less.parse(text, { ...options, processImports: false });
    return `read ${styleText(withoutComments(text))}`;
  }
}

const INLINE = new Set(
  (
    "a abbr b bdi bdo big button cite code data del dfn em font i img input ins kbd label mark " +
    "meter nobr object output picture progress q s samp select small span strong sub sup " +
    "svg text textarea time tspan tt u var video audio slot canvas iframe embed br wbr"
  ).split(" "),
);

function html(text) {
  const words = [];
  const tag = (name, written) =>
    INLINE.has(name) || name.includes("-") ? written : `\0${written}\0`;
  const walk = (node, isKept) => {
    const name = node.tagName;
    if (node.nodeName === "#text") {
      words.push(
        isKept ? node.value : node.value.replace(/[ \t\r\n\f]+/g, " "),
      );
    } else if (node.nodeName === "#comment") {
      words.push(`\0<!--${noSpace(node.data)}-->\0`);
    } else if (name) {
      const attributes = node.attrs.map(({ name: key, value }) => {
        if (key === "style")
          return `style=${styleText(value).trim().replace(/;$/, "")}`;
        if (key === "class") return `class=${oneSpace(value)}`;
        return `${key}=${noSpace(value).replace(/["';]/g, "")}`;
      });
      words.push(tag(name, `<${name} ${attributes.join(" ")}>`));
    }
    if (name === "script" || name === "style") {
      const code = node.childNodes.map((child) => child.value).join("");
      const type =
        node.attrs.find((entry) => entry.name === "type")?.value ?? "";
      const isCode = /^$|javascript|module|babel|jsx/.test(type);
      if (name === "style") words.push(styleText(withoutComments(code)));
      else words.push(isCode ? anyScript(code) : noSpace(code));
      words.push(tag(name, `</${name}>`));
      return;
    }
    const isPre = isKept || name === "pre" || name === "textarea";
    for (const child of (node.content ?? node).childNodes ?? [])
      walk(child, isPre);
    if (name) words.push(tag(name, `</${name}>`));
  };
  walk(parseHtml(text.replace(/(<[a-z][\w-]*)(?=\{%)/gi, "$1 ")), false);
  return words
    .join("")
    .replace(/\s*(\0<[^\0]*>\0)\s*/g, "$1")
    .replaceAll("\0", "")
    .trim();
}

const reader = new MarkdownIt({ html: true }).use(footnotes);
reader.validateLink = () => true;
const onlyLetters = (text) =>
  text.replace(/[^\p{L}\p{N}]/gu, "").toLowerCase();
const letters = (text) => onlyLetters(withoutComments(text));
const usualFence = reader.renderer.rules.fence;
reader.renderer.rules.fence = (tokens, at, ...rest) => {
  const token = tokens[at];
  const language = token.info.trim().split(/[\s{]/)[0];
  if (
    /^(jsx?|tsx?|mjs|cjs|javascript|typescript|json[c5]?|s?css|less|html|vue|ya?ml|graphql|gql|toml|markdown|md|mdx|astro|svelte|py|python3?|py3|pyi|pycon)$/i.test(
      language,
    )
  ) {
    const isPython = /^py/i.test(language);
    const comments = isPython
      ? (token.content.match(/(?<=^|\s)#.*$/gm) ?? [])
      : [];
    const code = isPython
      ? onlyLetters(
          token.content
            .replace(/(?<=^|\s)#.*$/gm, "")
            .replace(/\bf(?=["'])/gi, ""),
        )
      : letters(token.content);
    return `<fence ${oneSpace(token.info)}>${code}${comments.map(letters).sort().join()}</fence>`;
  }
  return usualFence(tokens, at, ...rest);
};

function markdown(text) {
  const front =
    /^\uFEFF?---[ \t]*\r?\n([\s\S]*?)\r?\n---[ \t]*(?:\r?\n|$)/.exec(text);
  const body = front ? text.slice(front[0].length) : text;
  const page = reader
    .render(body.replace(/^ {1,3}(?=:{3,}[ \t]*$)/gm, ""))
    .replace(
      /(<pre[\s\S]*?<\/pre>)|[ \t\r\n]+/g,
      (_, kept) => kept?.replace(/[ \t]+$/gm, "") ?? " ",
    )
    .replace(/<!--[\s\S]*?-->/g, (comment) => noSpace(comment))
    .replace(
      / ?(<\/?(?:p|li|ul|ol|blockquote|h\d|table|thead|tbody|tr|t[hd]|hr|pre|fence|div)\b[^>]*>) ?/g,
      "$1",
    );
  return `${letters(front?.[1] ?? "")}\n${page.replace(/\[X\] /g, "[x] ").trim()}`;
}

const FENCE = /^([ \t]*)(`{3,}|~{3,})([^\n]*)\n([\s\S]*?)\n[ \t]*\2[ \t]*$/gm;

const withPlainFences = (text) =>
  text.replace(
    FENCE,
    (_, indent, mark, info, code) =>
      `${indent}${mark}${oneSpace(info)}\n${indent}${letters(code)}\n${indent}${mark}`,
  );

async function mdxPage(text) {
  const front = /^---[ \t]*\r?\n([\s\S]*?)\r?\n---[ \t]*(?:\r?\n|$)/.exec(text);
  const body = front ? text.slice(front[0].length) : text;
  const { value } = await mdx(withPlainFences(body), {
    jsx: false,
    development: false,
  });
  const code = script(String(value), "js").replace(/(?:\\n|\s)+/g, " ");
  return `${letters(front?.[1] ?? "")}\n${code}`;
}

function vuePage(text) {
  const { descriptor, errors } = vue.parse(text, {
    filename: "Page.vue",
    sourceMap: false,
  });
  if (errors.length) throw errors[0];
  const { template, script: main, scriptSetup, styles } = descriptor;
  const isTyped = /ts/.test(main?.lang ?? scriptSetup?.lang ?? "");
  let page = noSpace(template?.content ?? "");
  if (template && (template.lang ?? "html") === "html") {
    const result = vue.compileTemplate({
      source: template.content,
      filename: "Page.vue",
      id: "page",
      compilerOptions: {
        comments: false,
        expressionPlugins: isTyped ? ["typescript"] : [],
      },
    });
    if (result.errors.length) throw result.errors[0];
    page = anyScript(result.code)
      .replace(/(?:\\n|\s)+/g, " ")
      .replace(/;(?="\})/g, "")
      .replace(/#[\da-f]{3,8}\b/gi, (color) => color.toLowerCase());
  }
  const scripts = [main, scriptSetup].map((part) =>
    part ? script(part.content, part.lang ?? "js") : "",
  );
  const sheets = styles.map((sheet) =>
    sheet.lang === "sass" || sheet.lang === "stylus"
      ? sheet.content.trimEnd()
      : styleText(withoutComments(sheet.content)),
  );
  return [page, ...scripts, ...sheets].join("\n");
}

function sveltePage(text) {
  const styles = [];
  const bare = withPlainFences(text).replace(
    /<style[^>]*>([\s\S]*?)<\/style\s*>/g,
    (_, code) => {
      styles.push(styleText(withoutComments(code)));
      return "";
    },
  );
  const compiled = ["client", "server"].map((generate) => {
    const { js } = svelte(bare, {
      filename: "Page.svelte",
      generate,
      dev: false,
      warningFilter: () => false,
    });
    return anyScript(js.code).replace(/(?:\\n|\s)+/g, " ");
  });
  return [...compiled, ...styles].join("\n");
}

async function astroPage(text) {
  const styles = [];
  const bare = text.replace(
    /<style[^>]*>([\s\S]*?)<\/style\s*>/g,
    (_, code) => {
      styles.push(styleText(withoutComments(code)));
      return "";
    },
  );
  const scripts = [];
  const page = bare.replace(
    /(<script[^>]*>)([\s\S]*?)<\/script\s*>/g,
    (_, tag, code) => {
      scripts.push(anyScript(code));
      return `${tag}</script>`;
    },
  );
  const { code, diagnostics } = await astro(page, {
    filename: "/Page.astro",
    internalURL: "astro",
  });
  const wrong = diagnostics.find((entry) => entry.severity === 1);
  if (wrong) throw new Error(wrong.text);
  const tree = anyScript(code)
    .replace(/(?:\\n|\s)+/g, " ")
    .replaceAll('"},{"type":"TemplateElement","raw":"', "")
    .replace(
      /(style=\\")([^"\\]*)(\\")/g,
      (_, open, value, close) => open + styleText(value) + close,
    );
  return [tree, ...scripts, ...styles].join("\n");
}

const JUDGES = {
  javascript: (text, name) =>
    javascript(text.replace(/^#!.*/, ""), name.split(".").pop()),
  typescript: (text, name) =>
    script(text.replace(/^#!.*/, ""), name.split(".").pop()),
  css,
  scss,
  less: lessStyle,
  html,
  markdown,
  mdx: mdxPage,
  vue: vuePage,
  svelte: sveltePage,
  astro: astroPage,
};

const PAGES = new Set(["html", "vue", "svelte", "astro", "mdx"]);
const spaceless = (text) =>
  text
    .replace(/\\[nrt]|\s/g, "")
    .replace(
      /\{"type":"(?:StringLiteral|TemplateElement)","(?:value|raw)":""\},?/g,
      "",
    )
    .replace(/-{3,}/g, "---")
    .replace(/,(?=[\]}])/g, "");

function verdict(kind, left, right) {
  if (left === right) return "";
  if (PAGES.has(kind) && spaceless(left) === spaceless(right)) {
    return `SPACE ${near(left, right)}`;
  }
  return PAGES.has(kind)
    ? near(spaceless(left), spaceless(right))
    : near(left, right);
}

function near(left, right) {
  let at = 0;
  while (at < left.length && left[at] === right[at]) at += 1;
  const part = (text) => text.slice(Math.max(0, at - 60), at + 80);
  return `${part(left)}  =>  ${part(right)}`;
}

async function read(judge, path) {
  try {
    const text = readFileSync(path, "utf8")
      .replace(/^\uFEFF/, "")
      .replace(/\r\n?/g, "\n");
    return { tree: await judge(text, path) };
  } catch (error) {
    return {
      error: String(error?.message ?? error)
        .split("\n")
        .slice(0, 3)
        .join(" ")
        .slice(0, 300),
    };
  }
}

for await (const line of createInterface({ input: process.stdin })) {
  const { kind, before, after } = JSON.parse(line);
  const judge = JUDGES[kind];
  const first = await read(judge, before);
  const results = [];
  for (const path of after) {
    if (first.error !== undefined || path === null) {
      results.push(null);
      continue;
    }
    const second = await read(judge, path);
    if (second.error !== undefined) results.push(`BROKEN ${second.error}`);
    else results.push(verdict(kind, first.tree, second.tree));
  }
  process.stdout.write(
    `${JSON.stringify({ error: first.error ?? null, results })}\n`,
  );
}
