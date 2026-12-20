import { createHighlighter } from "shiki";

const themes = { light: "github-light-default", dark: "github-dark-default" };

const grammars = [
  "bash",
  "toml",
  "json",
  "jsonc",
  "yaml",
  "typescript",
  "tsx",
  "javascript",
  "python",
  "rust",
  "go",
  "diff",
  "dotenv",
  "html",
  "css",
  "markdown",
  "ini",
  "xml",
  "ruby",
  "sql",
];

const labels = {
  bash: "Shell",
  console: "Terminal",
  output: "Output",
  toml: "TOML",
  json: "JSON",
  jsonc: "JSON",
  yaml: "YAML",
  typescript: "TypeScript",
  tsx: "TSX",
  javascript: "JavaScript",
  python: "Python",
  rust: "Rust",
  go: "Go",
  diff: "Diff",
  dotenv: ".env",
  html: "HTML",
  css: "CSS",
  markdown: "Markdown",
  ini: "INI",
  xml: "XML",
  ruby: "Ruby",
  sql: "SQL",
  text: "Text",
};

const aliases = {
  ts: "typescript",
  js: "javascript",
  py: "python",
  rs: "rust",
  yml: "yaml",
  sh: "bash",
  shell: "bash",
  env: "dotenv",
  md: "markdown",
  rb: "ruby",
};

const commandWords =
  /^(rasp|git|npm|npx|pnpm|yarn|bun|cargo|curl|brew|cd|echo|printf|export|cat|mkdir|cp|mv|rm|ls|touch|jq|node|python3?|pip|uv|go|docker|gh|irm|iex|sh|bash|time|hyperfine|env|for|while|if|test|set|source|claude|codex|wc|sort|xargs|find|grep|chmod|RASP_\w+=|[A-Z_]+=\S*\s)/;

let highlighter;

export async function loadHighlighter() {
  highlighter ??= await createHighlighter({
    themes: Object.values(themes),
    langs: grammars,
  });
  return highlighter;
}

function escape(text) {
  return text
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;");
}

function looksLikeJson(text) {
  const trimmed = text.trim();
  if (!/^[[{]/.test(trimmed)) return false;
  try {
    JSON.parse(trimmed);
    return true;
  } catch {
    return /^\{\s*\n\s*"/.test(trimmed);
  }
}

function looksLikeToml(lines) {
  const meaningful = lines.filter(
    (line) => line.trim() && !line.trim().startsWith("#"),
  );
  if (meaningful.length === 0) return false;
  const tomlish = meaningful.filter(
    (line) =>
      /^\s*\[\[?[\w.\-" *]+\]\]?\s*$/.test(line) ||
      /^\s*[\w.\-"]+\s*=\s*\S/.test(line) ||
      /^\s*["\]\}]/.test(line) ||
      /^\s+\S/.test(line),
  );
  return (
    meaningful.some((line) => /^\s*[\w.\-"]+\s*=\s*\S/.test(line)) &&
    tomlish.length === meaningful.length
  );
}

function looksLikeYaml(lines) {
  const meaningful = lines.filter(
    (line) => line.trim() && !line.trim().startsWith("#"),
  );
  if (meaningful.length < 2) return false;
  const pairs = meaningful.filter((line) =>
    /^\s*(- )?[\w.\-"/${}]+:(\s|$)/.test(line),
  );
  return (
    /^\s*(- )?[\w-]+:(\s|$)/.test(meaningful[0]) &&
    pairs.length >= 2 &&
    meaningful.every((line) =>
      /^\s*(- )?[\w.\-"/${}]+:(\s|$)|^\s*- |^\s+\S/.test(line),
    )
  );
}

export function isCommandLine(line) {
  return (
    commandWords.test(line.trim()) &&
    !/^\S+\.(ts|js|py|rs|go|md|json|toml|yaml|yml):?$/.test(line.trim())
  );
}

export function detect(text) {
  const lines = text.split("\n");
  if (lines.some((line) => /^\$ /.test(line))) return "console";
  if (/^#!/.test(text)) return "bash";
  if (/^<\?xml/.test(text)) return "xml";
  if (/^<(!doctype|html)/i.test(text)) return "html";
  if (/^(import|export) /m.test(text) && /[;{}]\s*$/m.test(text)) return "tsx";
  if (looksLikeJson(text)) return "json";
  if (looksLikeToml(lines)) return "toml";
  if (looksLikeYaml(lines)) return "yaml";
  const meaningful = lines.filter((line) => line.trim());
  if (
    meaningful.length > 0 &&
    meaningful.every(
      (line, index) =>
        isCommandLine(line) ||
        /\\$/.test(meaningful[index - 1] ?? "") ||
        /^\s*#/.test(line),
    )
  ) {
    return "bash";
  }
  return "output";
}

function span(content, style) {
  if (!content) return "";
  const vars = Object.entries(style ?? {})
    .map(([key, value]) => `${key}:${value}`)
    .join(";");
  return vars
    ? `<span style="${vars}">${escape(content)}</span>`
    : escape(content);
}

function tokenLines(code, lang) {
  const { tokens } = highlighter.codeToTokens(code, {
    lang,
    themes,
    defaultColor: false,
  });
  return tokens.map((line) =>
    line.map((token) => span(token.content, token.htmlStyle)).join(""),
  );
}

function wrapLine(html, kind) {
  return `<span class="line${kind ? ` ${kind}` : ""}">${html}</span>`;
}

const levelClass = {
  error: "o-err",
  warn: "o-warn",
  warning: "o-warn",
  info: "o-info",
  note: "o-info",
  hint: "o-info",
};

function outputLine(raw, state) {
  const text = escape(raw);
  if (state.diff) {
    if (/^@@/.test(raw)) return `<span class="o-info">${text}</span>`;
    if (/^\+(?!\+\+)/.test(raw)) return `<span class="o-add">${text}</span>`;
    if (/^-(?!--)/.test(raw)) return `<span class="o-del">${text}</span>`;
    if (/^(\+\+\+|---) /.test(raw))
      return `<span class="o-strong">${text}</span>`;
  }
  const diagnostic = raw.match(
    /^(\s*)(\d+:\d+)(\s+)(error|warn|warning|info|note|hint)(\s+)(.*?)(\s{2,})([a-z][\w./-]*)$/,
  );
  if (diagnostic) {
    const [, lead, position, gap1, level, gap2, message, gap3, rule] =
      diagnostic;
    state.level = levelClass[level];
    return `${lead}<span class="o-dim">${position}</span>${gap1}<span class="${levelClass[level]}">${level}</span>${gap2}${escape(message)}${gap3}<span class="o-dim">${escape(rule)}</span>`;
  }
  const loose = raw.match(
    /^(\s*)(\d+:\d+)(\s+)(error|warn|warning|info|note|hint)\b(.*)$/,
  );
  if (loose) {
    const [, lead, position, gap, level, rest] = loose;
    state.level = levelClass[level];
    return `${lead}<span class="o-dim">${position}</span>${gap}<span class="${levelClass[level]}">${level}</span>${escape(rest)}`;
  }
  const labelled = raw.match(
    /^(\s*)(error|warning|warn|note|hint)(\[[^\]]+\])?(:)(.*)$/,
  );
  if (labelled) {
    const [, lead, level, code = "", colon, rest] = labelled;
    return `${lead}<span class="${levelClass[level]}">${level}${escape(code)}</span>${colon}${escape(rest)}`;
  }
  const gutter = raw.match(/^(\s*)(│|\|)(.*)$/);
  if (gutter) {
    const [, lead, bar, rest] = gutter;
    const caret = rest.match(/^(\s*)(\^+)(.*)$/);
    if (caret)
      return `${lead}<span class="o-dim">${bar}</span>${caret[1]}<span class="${state.level ?? "o-warn"}">${caret[2]}</span>${escape(caret[3])}`;
    return `${lead}<span class="o-dim">${bar}</span>${escape(rest)}`;
  }
  if (/^\s*(✓|ok\b|PASS\b|passed\b)/.test(raw))
    return `<span class="o-ok">${text}</span>`;
  if (/^\s*(✗|×|FAIL\b|failed\b)/.test(raw))
    return `<span class="o-err">${text}</span>`;
  if (/^\s*! /.test(raw)) return `<span class="o-warn">${text}</span>`;
  if (
    /^(Checked|Formatted|Linted|Ran|Scanned|Found|Done|Finished) .* in [\d.]+\s?(ms|µs|s)\b/.test(
      raw,
    )
  )
    return `<span class="o-dim">${text}</span>`;
  if (/^[A-Z][\w ]*:$/.test(raw))
    return `<span class="o-strong">${text}</span>`;
  const flag = raw.match(
    /^(\s+)((?:-\w, )?--?[\w-]+(?:[ =]<[^>]+>|\s\[[^\]]+\])*)(.*)$/,
  );
  if (flag)
    return `${flag[1]}<span class="o-flag">${escape(flag[2])}</span>${escape(flag[3])}`;
  if (/^[\w@.\-/]+\.\w+$/.test(raw) || /^[\w@.\-]+\/[\w@.\-/]+$/.test(raw))
    return `<span class="o-strong">${text}</span>`;
  return text;
}

function outputLines(code) {
  const lines = code.split("\n");
  const state = { diff: lines.some((line) => /^@@ /.test(line)) };
  return lines.map((line) => outputLine(line, state));
}

function sessionLines(code) {
  const lines = code.split("\n");
  const rendered = [];
  const state = { diff: lines.some((line) => /^@@ /.test(line)) };
  for (let index = 0; index < lines.length; index += 1) {
    const line = lines[index];
    if (!line.startsWith("$ ")) {
      rendered.push(wrapLine(outputLine(line, state), "out"));
      continue;
    }
    const command = [line.slice(2)];
    while (/\\$/.test(command.at(-1)) && index + 1 < lines.length) {
      index += 1;
      command.push(lines[index]);
    }
    tokenLines(command.join("\n"), "bash").forEach((html, position) => {
      rendered.push(
        wrapLine(
          `${position === 0 ? '<span class="prompt" aria-hidden="true">$ </span>' : ""}${html}`,
          "cmd",
        ),
      );
    });
  }
  return rendered;
}

function commandsOf(code) {
  const lines = code.split("\n");
  const commands = [];
  for (let index = 0; index < lines.length; index += 1) {
    if (!lines[index].startsWith("$ ")) continue;
    const command = [lines[index].slice(2)];
    while (/\\$/.test(command.at(-1)) && index + 1 < lines.length) {
      index += 1;
      command.push(lines[index]);
    }
    commands.push(command.join("\n"));
  }
  return commands.join("\n");
}

export function render(code, requested, title) {
  const text = code.replace(/\n+$/, "");
  const lang = aliases[requested] ?? requested ?? detect(text);
  let lines;
  let copy = text;
  if (lang === "console") {
    lines = sessionLines(text);
    copy = commandsOf(text);
  } else if (lang === "bash") {
    const source = text.split("\n");
    lines = tokenLines(text, "bash").map((html, index) => {
      const starts =
        source[index].trim() &&
        !/^\s*#/.test(source[index]) &&
        !/\\$/.test(source[index - 1] ?? "") &&
        !/^\s/.test(source[index]);
      return wrapLine(
        `${starts ? '<span class="prompt" aria-hidden="true">$ </span>' : ""}${html}`,
        "cmd",
      );
    });
  } else if (grammars.includes(lang)) {
    lines = tokenLines(text, lang).map((html) => wrapLine(html));
  } else {
    lines = outputLines(text).map((html) => wrapLine(html));
  }
  const label = labels[lang] ?? lang;
  const kind =
    lang === "console" || lang === "bash"
      ? "term"
      : lang === "output" || lang === "text"
        ? "plain"
        : "source";
  const head = title
    ? `<div class="code-head"><span class="code-title">${escape(title)}</span><span class="code-lang">${escape(label)}</span></div>`
    : "";
  const source =
    kind === "term" ? `data-copy="${escape(copy)}"` : "data-copy-pre";
  const button = `<button type="button" class="copy" ${source} aria-label="Copy ${title ? escape(title) : "code"} to clipboard">Copy</button>`;
  const pre = `<pre tabindex="0" class="${kind}"${title ? "" : ` data-lang="${escape(label)}"`}><code>${lines.join("")}</code></pre>`;
  return `<figure class="code-block${title ? " titled" : ""}" data-kind="${kind}">${head}${pre}${button}</figure>`;
}
