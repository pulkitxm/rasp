import type { Block, Option } from "./markup";

export type RuleExample = {
  path: string;
  code: string;
  output: string;
  legend?: string;
};

export type RuleDoc = {
  flags: Block[];
  example?: RuleExample;
  fix: Block[];
  options?: Option[];
  optionExample?: string;
  notes?: string[];
};

const log = "console.log";
const awsKey = "AKIA" + "ABCDEFGHIJKLMNOP";
const keyHeader = "-----BEGIN " + "PRIVATE KEY-----";

export const ruleDocs: Record<string, RuleDoc> = {
  "no-em-dash": {
    flags: [
      "Every em-dash character (U+2014) in any text file: code, strings, comments, Markdown, YAML and the rest. Em-dashes often arrive from pasted prose and read badly in plain text, so many teams ban them outright.",
    ],
    example: {
      path: "notes.md",
      code: "Fast <U+2014> and small.\nEnd<U+2014>here.",
      output:
        "notes.md:1:6: warning [no-em-dash] em-dash found; use a comma, colon or separate sentence\nnotes.md:2:4: warning [no-em-dash] em-dash found; use a comma, colon or separate sentence",
      legend: "`<U+2014>` stands for the em-dash character.",
    },
    fix: [
      "`rasp --fix` replaces each em-dash with a comma and a space, and removes the spaces that surrounded it. `Fast <U+2014> and small.` becomes `Fast, and small.` and `End<U+2014>here.` becomes `End, here.` Read the result: a colon or a new sentence is sometimes the better choice.",
      "Only prose is changed: comments, sentences in Markdown, and plain paragraphs in `.txt`, `.rst` and `.adoc` files and in files such as `README` and `AUTHORS`. An em-dash in a string, in JSON, YAML, TOML, CSV or HTML, in Markdown front matter, code, math, an HTML tag, a link target or a heading, in a table, a code example or an indented block of a text file, or at the edge of a line is reported and left for you, since a program or a link may depend on it. So is one inside quotes or backticks, between two numbers, next to a path, in a run of dashes, and in a comment that a program reads.",
    ],
    notes: [
      "The en-dash (U+2013) and the hyphen are not flagged.",
      'The rule is a warning in the recommended preset. Set it to `"error"` to fail CI on it.',
    ],
  },
  "no-comments": {
    flags: [
      "Every comment in every language rasp can lex: line comments, block comments, doc comments, HTML comments and shell or Python `#` comments. It is off in the recommended preset and an error in strict.",
      "In HTML, Vue, Svelte, Astro and SVG files it reads the `<script>` and `<style>` blocks as well as the markup. Lua, Dart, Scala, Groovy, Erlang, Elixir, Lisp, Nim, Julia, R, CMake, GraphQL, Zig, Haskell and Protocol Buffers are read too; in these, except in Lua, rasp stops at a line it cannot read for certain, such as the start of a text over several lines, and reports nothing after it. INI files and ignore files such as `.gitignore` are left out.",
      "Comments that tools read are kept, so the rule does not break your toolchain. These are always allowed:",
      {
        list: [
          "Shebangs and `/*! ... */` license blocks.",
          "`SPDX-` license lines and `@license`, `@preserve`, `@generated`, `@jsx` and similar pragmas.",
          "Lint and format directives: `eslint-disable`, `oxlint-disable`, `biome-ignore`, `prettier-ignore`, `deno-lint-ignore`, `stylelint-disable`, `markdownlint-disable`, `[html-validate-disable-next ...]`, `rasp-ignore` and more.",
          "TypeScript directives such as `@ts-expect-error` and `/// <reference ... />`.",
          "Python and other tool pragmas: `noqa`, `type: ignore`, `pyright:`, `mypy:`, `ruff:`, `fmt: off`, `isort:`, `pylint:`, `pragma:`, `nosec`.",
          "Go and Rust directives such as `go:generate`, `nolint`, `rustfmt::skip` and `clippy::`.",
          "Tool markers like `shellcheck`, `yaml-language-server:`, `swiftlint:`, `hadolint`, `tflint-ignore`, `region` and `endregion`.",
          "Generated-file banners such as `Code generated ... DO NOT EDIT.`",
          "Markers of other languages: `--!strict`, `luacheck:`, `stylua:` and `selene:` in Lua, `ignore:` in Dart, `scalafmt:`, `credo:`, `cmake-format:` and `clang-format`.",
        ],
      },
    ],
    example: {
      path: "src/total.ts",
      code: "// eslint-disable-next-line no-console\n/*! MIT license */\n// compute the total\nexport const total = 1; // trailing note",
      output:
        "src/total.ts:3:1: error [no-comments] comment found: // compute the total\nsrc/total.ts:4:25: error [no-comments] comment found: // trailing note",
    },
    fix: [
      "Delete the comment, or move what it says into a better name or a smaller function. There is no autofix, because deleting text without review is unsafe.",
    ],
    options: [
      {
        flag: "allow",
        text: 'A list of regular expressions. A comment that matches any of them is allowed. The pattern sees the comment with its markers, so `"^// keep:"` matches `// keep: reason`.',
      },
      {
        flag: "examples",
        text: "Set it to `true` to read code examples as well: fenced code blocks in Markdown, and `<code>` and `<pre>` elements with a class such as `language-js` in HTML. The name after the fence or in the class picks the language. The default is `false`, because an example often needs its comments.",
      },
    ],
    optionExample:
      '[rules]\nno-comments = { level = "error", allow = ["^// keep:", "^# keep:"] }',
    notes: [
      "The `recommended` preset turns this rule off, so the example shows the `strict` preset. `rasp check --rule no-comments` runs it at its strict level whatever the preset.",
      "To keep a few comments in one folder, turn the rule off there with an `[[overrides]]` entry.",
    ],
  },
  secrets: {
    flags: [
      "Strings that look like live credentials: AWS access keys (`AKIA` and `ASIA`), GitHub tokens (`ghp_`, `gho_`, `ghu_`, `ghs_`, `ghr_` and `github_pat_`), GitLab `glpat-` tokens, Slack `xox` tokens, Stripe live keys, Google API keys, npm tokens, PEM private keys and several other hosted API key formats.",
    ],
    example: {
      path: "deploy.env",
      code: `AWS_KEY=${awsKey}`,
      output:
        "deploy.env:1:9: error [secrets] possible AWS access key committed",
    },
    fix: [
      "Rotate the credential first: once it was committed, assume it leaked. Then remove it from the file, load it from the environment or a secret store, and rewrite git history if the repository is public.",
    ],
    notes: [
      "Every output masks the matched value wherever it shows the source line, in every format, the agent hook, MCP, the result cache and the excerpts `rasp lint` shows for the external linters: the first 4 characters stay and the rest become `*`, so the column and the caret still line up. A line flagged by another rule is masked the same way. After a private key header or the start of such a key, everything up to the end marker or the end of the line is masked. A later line of a key block is not masked when another rule reports it.",
      "Test fixtures that need a key-shaped string can use a `rasp-ignore secrets` comment on the line, or an `[[overrides]]` entry for the fixtures folder.",
      `A PEM block is reported on its \`${keyHeader}\` line. So is a key with short lines, or one that code joins from several strings. A key that stands apart from its header, as in a constant that code puts between the two markers later, is reported on its own line when the header is in the same file and the text starts like an RSA, EC, Ed25519, PKCS#8, OpenSSH or PGP key or follows a \`DEK-Info\` field, on one line or cut into lines of the same length. A PEM block written in base64, as in a Kubernetes Secret, is reported where the base64 starts. The header alone, as in the placeholder of a form or in a sentence, is no secret and is not reported.`,
      "Documented examples and placeholders are no secrets and are not reported: an AWS key that ends in `EXAMPLE`, the example tokens of the GitHub documentation, a token of words only such as `xoxb-your-bot-token`, and a token filled up with one character. Every output still masks them.",
      "The rule matches fixed patterns. It does not measure entropy, so a random password with no known prefix is not found.",
    ],
  },
  "conflict-markers": {
    flags: [
      "Lines that start with a git conflict marker: `<<<<<<<` followed by a space or the end of the line, `>>>>>>> ` and `||||||| `. The `=======` separator alone is not reported, because it is also a valid Markdown heading underline.",
    ],
    example: {
      path: "src/merge.ts",
      code: "<<<<<<< HEAD\nconst a = 1;\n=======\nconst a = 2;\n>>>>>>> feature",
      output:
        "src/merge.ts:1:1: error [conflict-markers] merge conflict marker\nsrc/merge.ts:5:1: error [conflict-markers] merge conflict marker",
    },
    fix: [
      "Finish the merge: keep the right side, delete the markers and the other side, and test again.",
    ],
  },
  "invisible-unicode": {
    flags: [
      "Bidirectional control characters (U+202A to U+202E and U+2066 to U+2069), zero-width characters (U+200B to U+200D, U+2060), the byte order mark when it is not the first character, and the soft hyphen (U+00AD). These can make code read differently from how it runs, the attack known as Trojan Source.",
      "Characters that a text needs are left alone: joiners (U+200C and U+200D) next to a letter of a script that uses them, such as Arabic, Persian, Hindi or Bengali, a joiner between two emoji, and the zero-width space next to a letter of a script written without spaces, such as Thai or Khmer.",
    ],
    example: {
      path: "src/auth.ts",
      code: "const admin = false;<U+202E> // check\nconst z<U+200B> = 1;",
      output:
        "src/auth.ts:1:21: error [invisible-unicode] invisible character U+202E\nsrc/auth.ts:2:8: error [invisible-unicode] invisible character U+200B",
      legend: "`<U+202E>` and `<U+200B>` stand for the invisible characters.",
    },
    fix: [
      "`rasp --fix` deletes the characters. A byte order mark at the very start of a file is left alone, and so are the joiners and zero-width spaces named above.",
      "A character that may be there on purpose is reported and left for you: inside a string, in JSX and HTML text, in JSON, YAML, TOML and other data files, in a name or a word of a language that allows it there (such as Swift, C, CSS, PHP and shell), and in a comment or in Markdown next to punctuation, where it may keep two characters apart, as in `@<U+200B>name`.",
    ],
  },
  "debug-leftovers": {
    flags: [
      "Debugging calls left in source code:",
      {
        list: [
          `JavaScript, TypeScript, Vue, Svelte and Astro: \`${log}\`, \`console.debug\`, \`console.trace\` and \`console.dir\` calls, and a line that holds only \`debugger\`.`,
          "Python: `breakpoint()`, `pdb.set_trace()` and `import pdb` or `import ipdb`.",
          "Rust: `dbg!` calls.",
          "Ruby: `binding.pry`, `binding.irb` and `byebug`.",
        ],
      },
      "`console.error` and `console.warn` are not flagged, since they are often intended. A call in a comment or a string is not flagged either.",
    ],
    example: {
      path: "src/cart.py",
      code: "def total(items):\n    breakpoint()\n    return sum(items)",
      output:
        "src/cart.py:2:5: warning [debug-leftovers] debug leftover `breakpoint()`",
    },
    fix: [
      "Delete the call, or replace it with your logger. There is no autofix, because a removed call can change behavior.",
    ],
    options: [
      {
        flag: "allow_paths",
        text: 'Path prefixes, relative to the project root, where debug calls are allowed. `allow_paths = ["scripts/"]` skips everything under `scripts/`. These are plain prefixes, not globs.',
      },
    ],
    optionExample:
      '[rules]\ndebug-leftovers = { level = "error", allow_paths = ["scripts/", "examples/"] }',
  },
  "trailing-whitespace": {
    flags: [
      "Spaces and tabs at the end of a line. Markdown files are skipped, because two trailing spaces are a hard line break there. So are patches (`.patch`, `.diff`), where they belong to the changed lines, and tables (`.csv`, `.tsv`, `.tab`, `.psv`), where they belong to the last column.",
    ],
    example: {
      path: "src/cart.py",
      code: "def total(items):\n    items = list(items)\n    return sum(items)   ",
      output:
        "src/cart.py:3:22: warning [trailing-whitespace] trailing whitespace",
    },
    fix: [
      "`rasp --fix` removes the trailing spaces and tabs.",
      "Spaces that belong to a value are reported and left for you, because removing them changes what the program reads: inside a string, a template literal or a heredoc over several lines, a YAML block (`|` or `>`), an HTML attribute, `<pre>` and `<textarea>`, the text of an XML element, an assignment line or a `define` block of a Makefile, a page that shows its white space, and after a backslash.",
      "A file that rasp cannot read with certainty is reported and never changed. See [what a fix never touches](/docs/commands/check/#what-a-fix-never-touches).",
    ],
  },
  "final-newline": {
    flags: [
      "Text files that do not end with a newline, and files that end with more than one. Empty files are fine.",
    ],
    example: {
      path: "src/a.ts",
      code: "let a = 1;",
      output: "src/a.ts:1:11: warning [final-newline] missing final newline",
    },
    fix: [
      "`rasp --fix` adds the missing newline or removes the extra blank lines, keeping the file's line ending style. A file whose lines mostly end in CRLF gets CRLF, unless `no-crlf` is on.",
      "When a YAML file ends in a `|` or `>` block, or a file ends inside a heredoc or a string, its last line breaks are part of the value. A fix that would change the value is left for you.",
    ],
    notes: [
      "A file with blank lines at the end is reported as `extra blank lines at end of file`. In a patch (`.patch`, `.diff`) such a line belongs to the change, so it is not reported.",
    ],
  },
  "no-crlf": {
    flags: [
      "Windows CRLF line endings. Each one is reported, except in patches (`.patch`, `.diff`), where they belong to the changed lines, and in `.bat` and `.cmd` scripts, which need CRLF. It is off in the recommended preset.",
    ],
    example: {
      path: "src/a.ts",
      code: "let a = 1;<CR><LF>\nlet b = 2;<CR><LF>",
      output:
        "src/a.ts:1:11: error [no-crlf] CRLF line ending\nsrc/a.ts:2:11: error [no-crlf] CRLF line ending",
      legend: "`<CR><LF>` stands for a Windows line ending.",
    },
    fix: [
      "`rasp --fix` rewrites CRLF to LF. A CRLF inside a string or a heredoc is reported and left for you in a language that keeps it in the value, such as shell, PHP, C# and SQL, and so is one in a file that rasp cannot read with certainty.",
      "To stop CRLF coming back, add `* text=auto eol=lf` to `.gitattributes` or set `core.autocrlf` on Windows machines.",
    ],
    notes: [
      "The `recommended` preset turns this rule off, so the example shows the `strict` preset. `rasp check --rule no-crlf` runs it at its strict level whatever the preset.",
      "Turn it off for other files that must keep CRLF with an `[[overrides]]` entry.",
    ],
  },
  "max-lines": {
    flags: [
      "Files longer than a line budget. A final newline does not count as an extra line. Off in recommended and a warning in strict.",
    ],
    example: {
      path: "src/huge.ts",
      code: "(a file with 1,204 lines)",
      output: "src/huge.ts:1:1: warning [max-lines] 1204 lines, budget is 800",
    },
    fix: [
      "Split the file by responsibility. For generated files, exclude them with `files.exclude` or turn the rule off for them in `[[overrides]]`.",
    ],
    options: [
      {
        flag: "max",
        text: "The largest number of lines allowed.",
        default: "`800`",
      },
    ],
    optionExample: '[rules]\nmax-lines = { level = "warn", max = 1200 }',
    notes: [
      "The `recommended` preset turns this rule off, so the example shows the `strict` preset. `rasp check --rule max-lines` runs it at its strict level whatever the preset.",
    ],
  },
  "max-file-size": {
    flags: [
      "Text files larger than a byte budget. Large files slow every tool down and are often generated output that should not be committed. The other rules still read a file over the budget, up to 10 MiB. With the rule off, a file over 10 MiB is counted as skipped.",
      "`rasp check --rule max-file-size` measures every other file too, such as images, archives and lock files, and leaves out the files that Git LFS keeps. The pre-commit hook `check-added-large-files` becomes this command.",
    ],
    example: {
      path: "data/dump.json",
      code: "(a JSON file of 2,097,154 bytes)",
      output:
        "data/dump.json:1:1: warning [max-file-size] 2097154 bytes, budget is 1048576",
    },
    fix: [
      "Move the data out of the repository, use Git LFS, or exclude the path with `files.exclude` or `.raspignore` if it belongs there.",
    ],
    options: [
      {
        flag: "max_bytes",
        text: "The largest size allowed, in bytes.",
        default: "`1048576` (1 MiB)",
      },
    ],
    optionExample:
      '[rules]\nmax-file-size = { level = "error", max_bytes = 262144 }',
  },
  "json-syntax": {
    flags: [
      "`.json`, `.geojson` and `.webmanifest` files that do not parse as strict JSON. Files that are JSON with comments by convention are not checked, such as `tsconfig.json`, `tsconfig.*.json`, `jsconfig.json`, `settings.json`, `.eslintrc.json`, `devcontainer.json`, `biome.json`, `turbo.json`, `deno.json`, `renovate.json`, `.oxlintrc.json`, `.jsonc` and `.json5`. JSON Lines files (`.jsonl`) are skipped.",
      "Comments and trailing commas are allowed in files whose tool reads them: `appsettings*.json`, `api-extractor*.json`, `tsconfig-*.json`, `cspell.json`, `.cspell.json`, `cspell.config.json`, `typedoc.json`, `.mocharc.json`, `.oxfmtrc.json`, `asv.conf.json` and `bundleconfig.json`. Any other mistake in them is reported.",
      "A file with a byte that is not UTF-8, such as one in Latin-1, is reported, because JSON has to be UTF-8. A file in UTF-16 with a byte order mark is read as text.",
    ],
    example: {
      path: "config/app.json",
      code: '{\n  "name": "shop",\n  "private": true,\n}',
      output:
        "config/app.json:4:1: error [json-syntax] invalid JSON: key must be a string at line 4 column 1",
    },
    fix: [
      "Fix the syntax at the reported position. A trailing comma, as here, is the most common cause.",
    ],
  },
  "json-duplicate-keys": {
    flags: [
      'A key that stands twice in one object, also deep inside the file. JSON readers do not agree on what that means: most keep the last value and drop the others without a word. Every repeated key is reported with the line of the first one. Two spellings of one key, such as `"\\u0061"` and `"a"`, are the same key.',
      "All JSON files are read: `package.json`, `tsconfig.json`, `.jsonc`, `.json5` and the files that `json-syntax` leaves alone because they may hold comments. A file that does not parse is left to `json-syntax`, and JSON Lines files (`.jsonl`) are skipped.",
      'The key `"//"` may repeat, because `package.json` files use it for notes.',
    ],
    example: {
      path: "package.json",
      code: '{\n  "scripts": {\n    "build": "tsc",\n    "test": "vitest",\n    "build": "tsc --watch"\n  }\n}',
      output:
        'package.json:5:5: error [json-duplicate-keys] the key "build" is already on line 3 of this object, and most programs read only the last one',
    },
    fix: [
      "Keep the entry that is meant and remove the other, or give one of them another name.",
    ],
  },
  "toml-syntax": {
    flags: [
      "`.toml` files that do not parse, also because of a byte that is not UTF-8. A template is checked without its `{{ }}` and `{% %}` tags.",
    ],
    example: {
      path: "Cargo.toml",
      code: "name =",
      output:
        "Cargo.toml:1:7: error [toml-syntax] invalid TOML: string values must be quoted, expected literal string",
    },
    fix: ["Fix the syntax at the reported position."],
  },
  "lockfile-conflict": {
    flags: [
      "Directories that hold lockfiles from more than one JavaScript package manager: `package-lock.json` or `npm-shrinkwrap.json` (npm), `pnpm-lock.yaml`, `yarn.lock` and `bun.lock` or `bun.lockb`. Two lockfiles mean two tools disagree on what gets installed. The finding is reported on the `package.json` of that directory, or on its first lockfile when the directory has no `package.json`.",
    ],
    example: {
      path: "web/",
      code: "web/package.json\nweb/package-lock.json\nweb/yarn.lock",
      output:
        "web/package.json:1:1: error [lockfile-conflict] lockfiles from 2 package managers: npm, yarn",
    },
    fix: [
      "Pick one package manager, delete the other lockfile, and set `packageManager` in `package.json` so everyone uses the same one.",
    ],
    notes: [
      "Lockfiles are never read by the other rules. This rule only looks at their names.",
    ],
  },
  "todo-comments": {
    flags: [
      "`TODO`, `FIXME`, `XXX` and `HACK` markers inside comments. The same words in strings or code are not reported. Off in recommended and a warning in strict.",
    ],
    example: {
      path: "src/cart.py",
      code: "# TODO: remove\nx = 1  # FIXME later",
      output:
        "src/cart.py:1:1: warning [todo-comments] TODO marker\nsrc/cart.py:2:8: warning [todo-comments] FIXME marker",
    },
    fix: [
      "Do the work, or move it to your issue tracker and delete the marker.",
    ],
    notes: [
      "The `recommended` preset turns this rule off, so the example shows the `strict` preset. `rasp check --rule todo-comments` runs it at its strict level whatever the preset.",
    ],
  },
  "no-smart-quotes": {
    flags: [
      "Curly quotes (U+2018, U+2019, U+201C and U+201D) in code files. They usually come from a word processor or chat and break string literals. Markdown, JSON, TOML, YAML and plain text files are skipped, since curly quotes are fine in prose.",
    ],
    example: {
      path: "src/a.ts",
      code: "const s = “hello”;",
      output:
        "src/a.ts:1:11: warning [no-smart-quotes] curly quote in code\nsrc/a.ts:1:17: warning [no-smart-quotes] curly quote in code",
    },
    fix: [
      "`rasp --fix` replaces single curly quotes with `'` and double curly quotes with `\"`. Only code in which a curly quote is always an error is changed: JavaScript, TypeScript, Python, Rust, Go, Java, Kotlin, Swift, C, C++ and C#, and comments. Curly quotes inside a string, in JSX and HTML text, or in a language where they are part of a word, such as shell, PHP and CSS, are reported and left for you.",
    ],
    notes: [
      "The `recommended` preset turns this rule off, so the example shows the `strict` preset. `rasp check --rule no-smart-quotes` runs it at its strict level whatever the preset.",
    ],
  },
};
