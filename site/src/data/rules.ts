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
      "Strings that look like live credentials: AWS access keys (`AKIA` and `ASIA`), GitHub tokens (`ghp_`, `gho_`, `ghu_`, `ghs_`, `ghr_` and `github_pat_`), GitLab `glpat-` tokens, Slack `xox` tokens, Stripe live keys, Google API keys, npm tokens, Cloudflare keys and tokens, signed JSON Web Tokens, PEM private keys and several other hosted API key formats.",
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
      "The rule also reads files that Git tracks although rasp leaves them out elsewhere, because they are pushed with the rest: a key added with `git add -f` that `.gitignore` or `.git/info/exclude` matches, and a committed bundle in an output folder such as `dist`, `build` or `.next`. It reads minified files (`*.min.*`) and source maps up to 10 MiB too, in any folder that rasp reads. Every other rule, `rasp fmt` and `rasp lint` leave those files alone. The rule does not read a file there that Git does not track, anything that `[files] exclude`, `.raspignore` or `.ignore` leaves out, or folders of foreign packages such as `node_modules`, `vendor` and `.venv`.",
      "An older Cloudflare key has no prefix, so it is found by the name in front of it, such as `CLOUDFLARE_API_TOKEN` or `CF_API_KEY`. A JSON Web Token is reported when its header and claims can be read and it carries a signature. The sample token of jwt.io, the keys of a local Supabase and a Supabase key with the role `anon`, which every visitor of the site can read anyway, are not reported. Neither is a token that ended before 2027, or one without an end that names no user, role or scope, such as those in the tests of a library. A token that ended opens nothing any more, but anyone can still read its claims, so names and addresses in it stay public. Remove such a token yourself.",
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
      "`.json`, `.geojson` and `.webmanifest` files that do not parse as strict JSON. JSON Lines files (`.jsonl`) are skipped.",
      "Comments and trailing commas are allowed in `.jsonc` and `.code-workspace` files and in files whose tool reads them: `tsconfig.json`, `tsconfig.*.json`, `jsconfig.json`, `settings.json`, `.eslintrc.json`, `devcontainer.json`, `biome.json`, `turbo.json`, `deno.json`, `renovate.json`, `.oxlintrc.json`, `.swcrc`, `appsettings*.json`, `api-extractor*.json`, `tsconfig-*.json`, `cspell.json`, `.cspell.json`, `cspell.config.json`, `typedoc.json`, `.mocharc.json`, `.oxfmtrc.json`, `asv.conf.json` and `bundleconfig.json`. Any other mistake in them is reported, but not that such a settings file is empty. `.json5` files and `.babelrc` are read as JSON5.",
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
      "All JSON files are read: `package.json`, `tsconfig.json`, `.jsonc`, `.json5` and the files that may hold comments. A file that does not parse is left to `json-syntax`, and JSON Lines files (`.jsonl`) are skipped.",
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
  "css-baseline": {
    flags: [
      "Properties, values, at-rules, functions, media features and selectors that not every current browser has supported for at least 30 months. What stands inside of `@supports` is not reported.",
    ],
    example: {
      path: "app.css",
      code: "a { backdrop-filter: blur(4px); }",
      output:
        "app.css:1:5: error [css-baseline] CSS property backdrop-filter isn't part of the chosen Baseline.",
    },
    fix: ["Write something older, or put it inside of `@supports`."],
    options: [
      {
        flag: "available",
        text: '`"widely"` is the default and asks for 30 months in every current browser. `"newly"` accepts what every one of them supports today, and a year such as `2023` what they all supported by then.',
      },
      {
        flag: "allow_properties",
        text: "A list of properties that stay allowed.",
      },
      {
        flag: "allow_property_values",
        text: "A table of properties, each with a list of values that stay allowed.",
      },
      {
        flag: "allow_at_rules",
        text: "A list of at-rules that stay allowed, without the `@`.",
      },
      {
        flag: "allow_functions",
        text: "A list of functions that stay allowed, without the brackets.",
      },
      {
        flag: "allow_media_conditions",
        text: "A list of media features that stay allowed.",
      },
      {
        flag: "allow_selectors",
        text: "A list of pseudo-classes and pseudo-elements that stay allowed, without the colons.",
      },
    ],
    notes: [
      "The rule is off in every preset. Turn it on under `[rules]` in `rasp.toml`.",
    ],
  },
  "css-deprecated-media-type": {
    flags: [
      "Media types such as `tv` and `handheld` were removed from CSS. Browsers still read them, but they never match, so the styles inside are dead.",
    ],
    example: {
      path: "app.css",
      code: "@media tv {\n  a { color: red; }\n}",
      output:
        "app.css:1:8: error [css-deprecated-media-type] Unexpected deprecated media type: tv",
    },
    fix: [
      "Use `screen`, `print` or `all`, or ask for a feature such as `(width < 600px)`.",
    ],
    options: [
      { flag: "allow", text: "A list of media types that stay allowed." },
    ],
    notes: [
      "The rule is off in the recommended preset and a warning in strict. Turn it on under `[rules]` in `rasp.toml`.",
    ],
  },
  "css-descending-specificity": {
    flags: [
      "A selector that comes after a stronger one for the same element. The later rule looks as if it wins, but the earlier one does.",
    ],
    example: {
      path: "app.css",
      code: "nav a { color: red; }\na { color: blue; }",
      output:
        "app.css:2:1: error [css-descending-specificity] Descending specificity selector found. This selector specificity is (0, 0, 1)",
    },
    fix: ["Write the weaker selector first."],
    notes: [
      "The rule is off in the recommended preset and a warning in strict. Turn it on under `[rules]` in `rasp.toml`.",
    ],
  },
  "css-duplicate-at-import-rules": {
    flags: ["The same file in two `@import` rules with the same conditions."],
    example: {
      path: "app.css",
      code: '@import "a.css";\n@import "a.css";',
      output:
        "app.css:2:2: error [css-duplicate-at-import-rules] Each @import should be unique unless differing by media queries.",
    },
    fix: ["Remove one of them."],
    notes: [
      "The rule is off in the recommended preset and an error in strict. Turn it on under `[rules]` in `rasp.toml`.",
    ],
  },
  "css-duplicate-custom-properties": {
    flags: [
      "A custom property that one block sets twice. Only the last value counts.",
    ],
    example: {
      path: "app.css",
      code: "a { --gap: 1px; --gap: 2px; }",
      output:
        "app.css:1:17: error [css-duplicate-custom-properties] Duplicate custom properties can lead to unexpected behavior and may override previous declarations unintentionally.",
    },
    fix: ["Remove the value that is not meant."],
    notes: [
      "The rule is off in the recommended preset and an error in strict. Turn it on under `[rules]` in `rasp.toml`.",
    ],
  },
  "css-duplicate-font-names": {
    flags: [
      "A font that stands twice in one list. The second one can never be used.",
    ],
    example: {
      path: "app.css",
      code: 'a { font-family: "Inter", Arial, "Inter", sans-serif; }',
      output:
        'app.css:1:34: error [css-duplicate-font-names] Duplicate font names are redundant and unnecessary: "Inter"',
    },
    fix: ["Remove the second one."],
    notes: [
      "The rule is off in the recommended preset and an error in strict. Turn it on under `[rules]` in `rasp.toml`.",
    ],
  },
  "css-duplicate-properties": {
    flags: [
      "A property that one block sets twice. Only the last value counts.",
    ],
    example: {
      path: "app.css",
      code: "a { color: red; margin: 0; color: blue; }",
      output:
        "app.css:1:28: error [css-duplicate-properties] Duplicate properties can lead to unexpected behavior and may override previous declarations unintentionally.",
    },
    fix: [
      "Remove the value that is not meant. A fallback for older browsers belongs into `@supports`.",
    ],
    notes: [
      "The rule is off in the recommended preset and a warning in strict. Turn it on under `[rules]` in `rasp.toml`.",
    ],
  },
  "css-duplicate-selectors": {
    flags: [
      "The same selector twice in one file, so the styles of one element are in two places.",
    ],
    example: {
      path: "app.css",
      code: "a { color: red; }\nb { color: red; }\na { margin: 0; }",
      output:
        'app.css:3:1: error [css-duplicate-selectors] Duplicate selector list "a".',
    },
    fix: ["Join the two blocks."],
    notes: [
      "The rule is off in every preset. Turn it on under `[rules]` in `rasp.toml`.",
    ],
  },
  "css-duplicate-selectors-keyframe-block": {
    flags: [
      "The same step twice in one `@keyframes`. One of them is often a typing mistake.",
    ],
    example: {
      path: "app.css",
      code: "@keyframes fade {\n  from { opacity: 0; }\n  from { opacity: 1; }\n}",
      output:
        "app.css:3:3: error [css-duplicate-selectors-keyframe-block] The duplicate keyframe selector is overwritten by later one.",
    },
    fix: ["Give the step its own name, or join the two."],
    notes: [
      "The rule is off in the recommended preset and an error in strict. Turn it on under `[rules]` in `rasp.toml`.",
    ],
  },
  "css-empty-block": {
    flags: [
      "A block without a declaration, often left behind after an edit. A block that holds a comment is not reported.",
    ],
    example: {
      path: "app.css",
      code: "a {}",
      output:
        "app.css:1:3: error [css-empty-block] An empty block isn't allowed.",
    },
    fix: ["Remove it."],
    notes: [
      "The rule is off in the recommended preset and a warning in strict. Turn it on under `[rules]` in `rasp.toml`.",
    ],
  },
  "css-empty-source": {
    flags: ["A `.css` file without a rule."],
    example: {
      path: "app.css",
      code: "",
      output:
        "app.css:1:1: error [css-empty-source] An empty source is not allowed.",
    },
    fix: ["Remove the file, and the lines that load it."],
    options: [
      {
        flag: "allow_comments",
        text: "`true` allows a file that holds only comments.",
      },
    ],
    notes: [
      "The rule is off in every preset. Turn it on under `[rules]` in `rasp.toml`.",
    ],
  },
  "css-excessive-selector-classes": {
    flags: [
      "Selectors with more classes than `max_classes`. They are hard to read and hard to overrule.",
    ],
    example: {
      path: "app.css",
      code: ".shop .tea.cup { color: red; }",
      output:
        "app.css:1:1: error [css-excessive-selector-classes] Expected this selector to have no more than 2 class selectors, but found 3.",
      legend: "The example sets `max_classes = 2` for the rule.",
    },
    fix: ["Use fewer classes, or split the selector."],
    options: [
      {
        flag: "max_classes",
        text: "The most classes that one selector may have. Without it the rule reports nothing.",
      },
    ],
    notes: [
      "The rule is off in every preset. Turn it on under `[rules]` in `rasp.toml`.",
    ],
  },
  "css-generic-font-names": {
    flags: [
      "A list of fonts that does not end in a generic family. When none of the fonts is installed, the browser picks one by itself.",
    ],
    example: {
      path: "app.css",
      code: "a { font-family: Arial; }",
      output:
        "app.css:1:18: error [css-generic-font-names] Generic font family missing.",
    },
    fix: [
      "End the list with `sans-serif`, `serif`, `monospace` or another generic family.",
    ],
    notes: [
      "The rule is off in the recommended preset and an error in strict. Turn it on under `[rules]` in `rasp.toml`.",
    ],
  },
  "css-important-in-keyframe": {
    flags: [
      "`!important` inside of `@keyframes`. Browsers ignore the whole declaration.",
    ],
    example: {
      path: "app.css",
      code: "@keyframes fade {\n  from { opacity: 0 !important; }\n}",
      output:
        "app.css:2:21: error [css-important-in-keyframe] Unexpected !important within a keyframes declaration.",
    },
    fix: ["Remove `!important`."],
    notes: [
      "The rule is off in the recommended preset and an error in strict. Turn it on under `[rules]` in `rasp.toml`.",
    ],
  },
  "css-important-styles": {
    flags: [
      "Every `!important`. It wins over all other rules, so the next change needs another one.",
    ],
    example: {
      path: "app.css",
      code: "a { color: red !important; }",
      output:
        "app.css:1:16: error [css-important-styles] Avoid the use of the !important style.",
    },
    fix: ["Use a stronger selector or a cascade layer."],
    notes: [
      "The rule is off in the recommended preset and a warning in strict. Turn it on under `[rules]` in `rasp.toml`.",
    ],
  },
  "css-invalid-direction-in-linear-gradient": {
    flags: [
      "A direction that `linear-gradient()` does not know, such as `top` without `to`. Browsers drop the declaration.",
    ],
    example: {
      path: "app.css",
      code: "a { background: linear-gradient(top, #fff, #000); }",
      output:
        "app.css:1:33: error [css-invalid-direction-in-linear-gradient] Unexpected nonstandard direction",
    },
    fix: [
      "Write `to top`, `to bottom left` and so on, or an angle such as `45deg`.",
    ],
    notes: [
      "The rule is off in the recommended preset and an error in strict. Turn it on under `[rules]` in `rasp.toml`.",
    ],
  },
  "css-invalid-grid-areas": {
    flags: [
      "Rows of `grid-template-areas` that do not have the same number of cells, empty rows, and areas that are not rectangles. Browsers drop the declaration.",
    ],
    example: {
      path: "app.css",
      code: 'a { grid-template-areas: "a a" "b b b"; }',
      output:
        "app.css:1:26: error [css-invalid-grid-areas] Inconsistent cell count in grid areas are not allowed.",
    },
    fix: ["Give each row the same number of cells. A `.` is an empty cell."],
    notes: [
      "The rule is off in the recommended preset and an error in strict. Turn it on under `[rules]` in `rasp.toml`.",
    ],
  },
  "css-invalid-position-at-import-rule": {
    flags: ["An `@import` after another rule. Browsers ignore it."],
    example: {
      path: "app.css",
      code: 'a { color: red; }\n@import "a.css";',
      output:
        "app.css:2:2: error [css-invalid-position-at-import-rule] This @import is in the wrong position.",
    },
    fix: ["Move it to the top of the file."],
    notes: [
      "The rule is off in the recommended preset and an error in strict. Turn it on under `[rules]` in `rasp.toml`.",
    ],
  },
  "css-irregular-whitespace": {
    flags: [
      "White space that is not a plain space, tab or line break, such as a vertical tab or a no-break space, outside of strings and comments.",
    ],
    example: {
      path: "app.css",
      code: "a\u000bb { color: red; }",
      output:
        "app.css:1:2: error [css-irregular-whitespace] Irregular whitespace found.",
    },
    fix: ["Write a plain space."],
    notes: [
      "The rule is off in the recommended preset and a warning in strict. Turn it on under `[rules]` in `rasp.toml`.",
    ],
  },
  "css-missing-var-function": {
    flags: [
      "The name of a custom property as a value without `var()`. Browsers drop the declaration.",
    ],
    example: {
      path: "app.css",
      code: "a { --gap: 1px; margin: --gap; }",
      output:
        "app.css:1:25: error [css-missing-var-function] CSS variables '--gap' is used without the 'var()' function",
    },
    fix: ["Write `var(--name)`."],
    notes: [
      "The rule is off in the recommended preset and an error in strict. Turn it on under `[rules]` in `rasp.toml`.",
    ],
  },
  "css-shorthand-property-overrides": {
    flags: [
      "A shorthand such as `margin` after a longer property such as `margin-top` in the same block. It sets the longer one again, so that line does nothing.",
    ],
    example: {
      path: "app.css",
      code: "a { margin-top: 1px; margin: 0; }",
      output:
        "app.css:1:22: error [css-shorthand-property-overrides] This shorthand property margin overrides the earlier margin-top declaration.",
    },
    fix: ["Write the shorthand first."],
    notes: [
      "The rule is off in the recommended preset and an error in strict. Turn it on under `[rules]` in `rasp.toml`.",
    ],
  },
  "css-syntax": {
    flags: [
      "CSS that does not parse, in a `.css` file, a `<style>` element or a `style` attribute. No other `css-` rule can check such a file, so this rule comes with them: as soon as one `css-` rule is on for a file, it is reported with the level of the strictest one.",
      "A comment for another rule, and a `rasp-ignore` comment without a name, do not hide it.",
    ],
    example: {
      path: "app.css",
      code: "a { color: red; }\n}",
      output:
        "app.css:2:1: error [css-syntax] invalid CSS: Expected a qualified rule, or an at rule but instead found '}'.",
    },
    fix: ["Fix the syntax at the reported position."],
    notes: [
      'Set `css-syntax = "error"` or `"warn"` under `[rules]` in `rasp.toml` to choose its level, also without another `css-` rule.',
      'With `css-syntax = "off"`, or a `rasp-ignore css-syntax` comment, the file counts as skipped: the summary names it as not checked in full, and a run with `--strict` fails.',
    ],
  },
  "css-unknown-at-rules": {
    flags: [
      "At-rules that are not part of CSS, mostly typing mistakes. The at-rules of Tailwind CSS 4, such as `@apply`, `@theme` and `@utility`, are known. Older ones, such as `@tailwind` and `@screen`, are not.",
    ],
    example: {
      path: "app.css",
      code: "@medya print {\n  a { color: red; }\n}",
      output:
        "app.css:1:2: error [css-unknown-at-rules] Unexpected unknown at-rule: medya",
    },
    fix: ["Correct the name. List at-rules of other tools under `ignore`."],
    options: [
      {
        flag: "ignore",
        text: "A list of at-rules that count as known, without the `@`.",
      },
    ],
    notes: [
      "The rule is off in the recommended preset and an error in strict. Turn it on under `[rules]` in `rasp.toml`.",
    ],
  },
  "css-unknown-function": {
    flags: ["Functions that are not part of CSS, mostly typing mistakes."],
    example: {
      path: "app.css",
      code: "a { color: rbg(0, 0, 0); }",
      output:
        "app.css:1:12: error [css-unknown-function] Unexpected unknown function: rbg",
    },
    fix: ["Correct the name. List functions of other tools under `ignore`."],
    options: [
      {
        flag: "ignore",
        text: "A list of functions that count as known, without the brackets.",
      },
    ],
    notes: [
      "The rule is off in the recommended preset and an error in strict. Turn it on under `[rules]` in `rasp.toml`.",
    ],
  },
  "css-unknown-media-feature-name": {
    flags: [
      "Media features that are not part of CSS. The query never matches.",
    ],
    example: {
      path: "app.css",
      code: "@media (min-tea: 600px) {\n  a { color: red; }\n}",
      output:
        "app.css:1:8: error [css-unknown-media-feature-name] Unexpected unknown media feature name.",
    },
    fix: ["Correct the name."],
    notes: [
      "The rule is off in the recommended preset and an error in strict. Turn it on under `[rules]` in `rasp.toml`.",
    ],
  },
  "css-unknown-property": {
    flags: [
      "Properties that are not part of CSS, mostly typing mistakes. Custom properties such as `--gap` and properties with a prefix such as `-webkit-` are not reported.",
    ],
    example: {
      path: "app.css",
      code: "a { colr: red; }",
      output:
        "app.css:1:5: error [css-unknown-property] Unknown property is not allowed.",
    },
    fix: ["Correct the name. List properties of other tools under `ignore`."],
    options: [
      { flag: "ignore", text: "A list of properties that count as known." },
    ],
    notes: [
      "The rule is off in the recommended preset and an error in strict. Turn it on under `[rules]` in `rasp.toml`.",
    ],
  },
  "css-unknown-pseudo-class": {
    flags: [
      "Pseudo-classes that are not part of CSS. Browsers drop the whole rule.",
    ],
    example: {
      path: "app.css",
      code: "a:hoverr { color: red; }",
      output:
        "app.css:1:3: error [css-unknown-pseudo-class] Unexpected unknown pseudo-class hoverr.",
    },
    fix: [
      "Correct the name. List pseudo-classes of other tools under `ignore`.",
    ],
    options: [
      {
        flag: "ignore",
        text: "A list of pseudo-classes that count as known, without the colon.",
      },
    ],
    notes: [
      "The rule is off in the recommended preset and an error in strict. Turn it on under `[rules]` in `rasp.toml`.",
    ],
  },
  "css-unknown-pseudo-element": {
    flags: [
      "Pseudo-elements that are not part of CSS. Browsers drop the whole rule.",
    ],
    example: {
      path: "app.css",
      code: "a::pseudo { color: red; }",
      output:
        "app.css:1:4: error [css-unknown-pseudo-element] Unexpected unknown pseudo-elements: pseudo",
    },
    fix: [
      "Correct the name. List pseudo-elements of other tools under `ignore`.",
    ],
    options: [
      {
        flag: "ignore",
        text: "A list of pseudo-elements that count as known, without the colons.",
      },
    ],
    notes: [
      "The rule is off in the recommended preset and an error in strict. Turn it on under `[rules]` in `rasp.toml`.",
    ],
  },
  "css-unknown-type-selector": {
    flags: [
      "Selectors for elements that HTML, SVG and MathML do not have. Names with a hyphen are custom elements and are not reported.",
    ],
    example: {
      path: "app.css",
      code: "unknown { color: red; }",
      output:
        "app.css:1:1: error [css-unknown-type-selector] Unknown type selector is not allowed.",
    },
    fix: ["Correct the name, or write a class."],
    notes: [
      "The rule is off in the recommended preset and an error in strict. Turn it on under `[rules]` in `rasp.toml`.",
    ],
  },
  "css-unknown-unit": {
    flags: ["Units that are not part of CSS. Browsers drop the declaration."],
    example: {
      path: "app.css",
      code: "a { width: 10pixels; }",
      output:
        "app.css:1:14: error [css-unknown-unit] Unexpected unknown unit: pixels",
    },
    fix: ["Correct the unit."],
    notes: [
      "The rule is off in the recommended preset and an error in strict. Turn it on under `[rules]` in `rasp.toml`.",
    ],
  },
  "css-unmatchable-anb-selector": {
    flags: [
      "A formula in `:nth-child()` and its relatives that matches no element, such as `0n`.",
    ],
    example: {
      path: "app.css",
      code: "a:nth-child(0) { color: red; }",
      output:
        "app.css:1:13: error [css-unmatchable-anb-selector] This selector will never match any elements.",
    },
    fix: ["Count from 1."],
    notes: [
      "The rule is off in the recommended preset and an error in strict. Turn it on under `[rules]` in `rasp.toml`.",
    ],
  },
  "css-useless-escape-in-string": {
    flags: ["A backslash in a string before a character that needs none."],
    example: {
      path: "app.css",
      code: 'a { content: "\\z"; }',
      output:
        "app.css:1:16: error [css-useless-escape-in-string] The character doesn't need to be escaped.",
    },
    fix: ["`rasp --fix` removes the backslash."],
    notes: [
      "The rule is off in the recommended preset and a warning in strict. Turn it on under `[rules]` in `rasp.toml`.",
    ],
  },
  "html-access-key": {
    flags: [
      "Elements with an `accesskey` attribute. The shortcuts differ between browsers and collide with those of screen readers.",
    ],
    example: {
      path: "page.html",
      code: '<button type="button" accesskey="s">Save</button>',
      output:
        "page.html:1:23: error [html-access-key] Avoid the accesskey attribute.",
    },
    fix: ["Remove the attribute."],
    notes: [
      "The rule is off in the recommended preset and an error in strict. Turn it on under `[rules]` in `rasp.toml`.",
    ],
  },
  "html-alt-text": {
    flags: [
      '`<img>`, `<area>`, `<input type="image">` and `<object>` without a text that can stand in for them.',
    ],
    example: {
      path: "page.html",
      code: '<img src="tea.png">',
      output:
        "page.html:1:1: error [html-alt-text] Provide a text alternative through the alt, aria-label, or aria-labelledby attribute.",
    },
    fix: ['Add `alt`. Write `alt=""` for a decoration.'],
    notes: [
      "The rule is off in the recommended preset and an error in strict. Turn it on under `[rules]` in `rasp.toml`.",
    ],
  },
  "html-ambiguous-anchor-text": {
    flags: [
      "Links whose text says nothing about where they lead, such as `click here` or `learn more`. Screen readers can list the links of a page without the text around them.",
    ],
    example: {
      path: "page.html",
      code: '<a href="/prices">click here</a>',
      output:
        "page.html:1:1: error [html-ambiguous-anchor-text] No ambiguous anchor descriptions allowed.",
    },
    fix: [
      "Say in the link where it leads. Set your own list of texts with `words`.",
    ],
    options: [
      {
        flag: "words",
        text: "The texts that are reported. Your list replaces the built-in one.",
      },
    ],
    notes: [
      "The rule is off in the recommended preset and an error in strict. Turn it on under `[rules]` in `rasp.toml`.",
    ],
  },
  "html-anchor-content": {
    flags: ["Links without content that a screen reader can read."],
    example: {
      path: "page.html",
      code: '<a href="/prices"></a>',
      output:
        "page.html:1:1: error [html-anchor-content] Provide screen reader accessible content when using a elements.",
    },
    fix: ["Add text, or an image with an `alt`."],
    notes: [
      "The rule is off in the recommended preset and an error in strict. Turn it on under `[rules]` in `rasp.toml`.",
    ],
  },
  "html-aria-activedescendant-with-tabindex": {
    flags: [
      "Elements with `aria-activedescendant` that the keyboard cannot reach.",
    ],
    example: {
      path: "page.html",
      code: '<div aria-activedescendant="first"></div>',
      output:
        "page.html:1:1: error [html-aria-activedescendant-with-tabindex] Enforce elements with aria-activedescendant are tabbable.",
    },
    fix: ['Add `tabindex="0"`.'],
    notes: [
      "The rule is off in the recommended preset and an error in strict. Turn it on under `[rules]` in `rasp.toml`.",
    ],
  },
  "html-aria-hidden-on-focusable": {
    flags: [
      'Elements that the keyboard can reach but `aria-hidden="true"` hides from screen readers. The focus lands on something that is not announced.',
    ],
    example: {
      path: "page.html",
      code: '<button type="button" aria-hidden="true">Save</button>',
      output:
        'page.html:1:1: error [html-aria-hidden-on-focusable] Incorrect use of aria-hidden="true" detected.',
    },
    fix: ["Remove `aria-hidden`, or take the element out of the tab order."],
    notes: [
      "The rule is off in the recommended preset and an error in strict. Turn it on under `[rules]` in `rasp.toml`.",
    ],
  },
  "html-aria-props-for-role": {
    flags: [
      "Roles without the `aria-` attributes that they need, such as `checkbox` without `aria-checked`.",
    ],
    example: {
      path: "page.html",
      code: '<span role="checkbox">Tea</span>',
      output:
        "page.html:1:7: error [html-aria-props-for-role] The element with the checkbox ARIA role does not have the required ARIA attributes.",
    },
    fix: ["Add the attribute, or use the element that has the role by itself."],
    notes: [
      "The rule is off in the recommended preset and an error in strict. Turn it on under `[rules]` in `rasp.toml`.",
    ],
  },
  "html-aria-props-supported-by-role": {
    flags: ["`aria-` attributes that the role of the element does not have."],
    example: {
      path: "page.html",
      code: '<a href="/prices" aria-checked="true">Prices</a>',
      output:
        "page.html:1:1: error [html-aria-props-supported-by-role] The ARIA attribute 'aria-checked' is not supported by this element.",
    },
    fix: ["Remove the attribute, or correct the role."],
    notes: [
      "The rule is off in the recommended preset and an error in strict. Turn it on under `[rules]` in `rasp.toml`.",
    ],
  },
  "html-aria-unsupported-elements": {
    flags: [
      "Roles and `aria-` attributes on elements that are never shown, such as `<meta>`, `<script>` and `<style>`.",
    ],
    example: {
      path: "page.html",
      code: '<meta charset="utf-8" role="meta">',
      output:
        "page.html:1:1: error [html-aria-unsupported-elements] Avoid the role attribute and aria-* attributes when using meta, html, script, and style elements.",
    },
    fix: ["Remove them."],
    notes: [
      "The rule is off in the recommended preset and an error in strict. Turn it on under `[rules]` in `rasp.toml`.",
    ],
  },
  "html-autofocus": {
    flags: [
      "The `autofocus` attribute. It moves the focus when the page loads, so people who use a screen reader miss what comes before.",
    ],
    example: {
      path: "page.html",
      code: '<input type="text" autofocus>',
      output:
        "page.html:1:20: error [html-autofocus] This element uses the autofocus attribute outside an allowed modal context.",
    },
    fix: ["Remove the attribute."],
    notes: [
      "The rule is off in the recommended preset and an error in strict. Turn it on under `[rules]` in `rasp.toml`.",
    ],
  },
  "html-button-type": {
    flags: ["`<button>` without a `type`. In a form it then sends the form."],
    example: {
      path: "page.html",
      code: "<button>Save</button>",
      output:
        "page.html:1:1: error [html-button-type] Provide an explicit type attribute for the button element.",
    },
    fix: ['Write `type="button"`, `submit` or `reset`.'],
    notes: [
      "The rule is off in the recommended preset and an error in strict. Turn it on under `[rules]` in `rasp.toml`.",
    ],
  },
  "html-distracting-elements": {
    flags: [
      "`<marquee>` and `<blink>`. They are no longer part of HTML, and moving text is hard to read.",
    ],
    example: {
      path: "page.html",
      code: "<marquee>Sale</marquee>",
      output:
        "page.html:1:1: error [html-distracting-elements] Don't use the 'marquee' element.",
    },
    fix: ["Use a plain element."],
    notes: [
      "The rule is off in the recommended preset and an error in strict. Turn it on under `[rules]` in `rasp.toml`.",
    ],
  },
  "html-duplicate-attributes": {
    flags: [
      "An attribute that one element has twice. Browsers keep the first and drop the second.",
    ],
    example: {
      path: "page.html",
      code: '<p class="a" class="b">Tea</p>',
      output:
        "page.html:1:14: error [html-duplicate-attributes] Duplicate attribute 'class'.",
    },
    fix: ["Remove the one that is not meant."],
    notes: [
      "The rule is off in the recommended preset and an error in strict. Turn it on under `[rules]` in `rasp.toml`.",
    ],
  },
  "html-focusable-interactive": {
    flags: [
      "Elements with a role such as `button` that the keyboard cannot reach.",
    ],
    example: {
      path: "page.html",
      code: '<div role="button">Save</div>',
      output:
        "page.html:1:1: error [html-focusable-interactive] The HTML element with the interactive role button is not focusable.",
    },
    fix: ['Add `tabindex="0"`, or use a `<button>`.'],
    notes: [
      "The rule is off in the recommended preset and an error in strict. Turn it on under `[rules]` in `rasp.toml`.",
    ],
  },
  "html-header-scope": {
    flags: [
      "The `scope` attribute on anything but `<th>`. It has no meaning there.",
    ],
    example: {
      path: "page.html",
      code: '<div scope="col">Price</div>',
      output:
        "page.html:1:6: error [html-header-scope] Avoid using the scope attribute on elements other than th elements.",
    },
    fix: ["Remove it, or make the cell a `<th>`."],
    notes: [
      "The rule is off in the recommended preset and an error in strict. Turn it on under `[rules]` in `rasp.toml`.",
    ],
  },
  "html-heading-content": {
    flags: ["Headings without content that a screen reader can read."],
    example: {
      path: "page.html",
      code: "<h1></h1>",
      output:
        "page.html:1:1: error [html-heading-content] Provide screen reader accessible content when using heading elements.",
    },
    fix: ["Add text, or remove the heading."],
    notes: [
      "The rule is off in the recommended preset and an error in strict. Turn it on under `[rules]` in `rasp.toml`.",
    ],
  },
  "html-html-lang": {
    flags: [
      "An `<html>` element without `lang`. Screen readers then guess how to pronounce the page.",
    ],
    example: {
      path: "page.html",
      code: "<html><body>Tea</body></html>",
      output:
        "page.html:1:1: error [html-html-lang] Provide a lang attribute when using the html element.",
    },
    fix: ['Add the language, such as `lang="en"`.'],
    notes: [
      "The rule is off in the recommended preset and an error in strict. Turn it on under `[rules]` in `rasp.toml`.",
    ],
  },
  "html-iframe-sandbox": {
    flags: [
      "`<iframe>` without `sandbox`, so the page in it may do all that yours may.",
    ],
    example: {
      path: "page.html",
      code: '<iframe src="/map" title="Map"></iframe>',
      output:
        "page.html:1:1: error [html-iframe-sandbox] Iframe doesn't have the sandbox attribute.",
    },
    fix: ["Add `sandbox` with the rights that the page needs."],
    notes: [
      "The rule is off in every preset. Turn it on under `[rules]` in `rasp.toml`.",
    ],
  },
  "html-iframe-title": {
    flags: [
      "`<iframe>` without `title`. Screen readers cannot say what it shows.",
    ],
    example: {
      path: "page.html",
      code: '<iframe src="/map"></iframe>',
      output:
        "page.html:1:1: error [html-iframe-title] Provide a title attribute when using iframe elements.",
    },
    fix: ["Add a title."],
    notes: [
      "The rule is off in the recommended preset and an error in strict. Turn it on under `[rules]` in `rasp.toml`.",
    ],
  },
  "html-interactive-element-to-noninteractive-role": {
    flags: [
      "Elements such as `<button>` and `<a>` with a role that hides that one can use them, such as `img`.",
    ],
    example: {
      path: "page.html",
      code: '<button type="button" role="img">Save</button>',
      output:
        "page.html:1:1: error [html-interactive-element-to-noninteractive-role] Interactive elements should not be assigned non-interactive roles.",
    },
    fix: ["Remove the role."],
    notes: [
      "The rule is off in the recommended preset and an error in strict. Turn it on under `[rules]` in `rasp.toml`.",
    ],
  },
  "html-key-with-click-events": {
    flags: ["Elements with a click handler and none for the keyboard."],
    example: {
      path: "page.html",
      code: '<div onclick="open()">Prices</div>',
      output:
        "page.html:1:1: error [html-key-with-click-events] Elements with onclick must also include at least one keyboard handler: onkeydown, onkeyup, or onkeypress.",
    },
    fix: ["Use a `<button>`, or add `onkeydown`, `onkeyup` or `onkeypress`."],
    notes: [
      "The rule is off in the recommended preset and an error in strict. Turn it on under `[rules]` in `rasp.toml`.",
    ],
  },
  "html-key-with-mouse-events": {
    flags: [
      "`onmouseover` without `onfocus`, and `onmouseout` without `onblur`. What they show stays hidden from people who use the keyboard.",
    ],
    example: {
      path: "page.html",
      code: '<div onmouseover="open()">Prices</div>',
      output:
        "page.html:1:1: error [html-key-with-mouse-events] onmouseover must be accompanied by onfocus.",
    },
    fix: ["Add the other handler."],
    notes: [
      "The rule is off in the recommended preset and an error in strict. Turn it on under `[rules]` in `rasp.toml`.",
    ],
  },
  "html-label-without-control": {
    flags: [
      "`<label>` elements without text, or without a form control that they belong to.",
    ],
    example: {
      path: "page.html",
      code: "<label>Name</label>",
      output:
        "page.html:1:1: error [html-label-without-control] A form label must be associated with an input.",
    },
    fix: ["Put the control into the label, or name its id with `for`."],
    options: [
      {
        flag: "input_components",
        text: "Elements that count as a form control.",
      },
      {
        flag: "label_attributes",
        text: "Attributes that count as the text of a label.",
      },
      { flag: "label_components", text: "Elements that count as a label." },
    ],
    notes: [
      "The rule is off in the recommended preset and an error in strict. Turn it on under `[rules]` in `rasp.toml`.",
    ],
  },
  "html-media-caption": {
    flags: ["`<audio>` and `<video>` without a track of captions."],
    example: {
      path: "page.html",
      code: '<video src="tea.mp4"></video>',
      output:
        "page.html:1:1: error [html-media-caption] Provide a track for captions when using audio or video elements.",
    },
    fix: ['Add `<track kind="captions">`, or `muted` when there is no sound.'],
    notes: [
      "The rule is off in the recommended preset and an error in strict. Turn it on under `[rules]` in `rasp.toml`.",
    ],
  },
  "html-noninteractive-element-interactions": {
    flags: [
      "Handlers for clicks and keys on elements that only hold content, such as headings and list items.",
    ],
    example: {
      path: "page.html",
      code: '<h2 onclick="open()">Prices</h2>',
      output:
        "page.html:1:1: error [html-noninteractive-element-interactions] Unexpected event handler on non-interactive element.",
    },
    fix: ["Put a `<button>` into the element and give it the handler."],
    notes: [
      "The rule is off in every preset. Turn it on under `[rules]` in `rasp.toml`.",
    ],
  },
  "html-noninteractive-element-to-interactive-role": {
    flags: [
      "Elements that only hold content with a role such as `button`. The role promises what the element does not do.",
    ],
    example: {
      path: "page.html",
      code: '<h2 role="button">Prices</h2>',
      output:
        "page.html:1:5: error [html-noninteractive-element-to-interactive-role] The HTML element h2 is non-interactive and should not have an interactive role.",
    },
    fix: ["Use the element that does it, such as `<button>`."],
    notes: [
      "The rule is off in the recommended preset and an error in strict. Turn it on under `[rules]` in `rasp.toml`.",
    ],
  },
  "html-noninteractive-tabindex": {
    flags: [
      "`tabindex` on elements that one cannot use. The keyboard stops there for nothing.",
    ],
    example: {
      path: "page.html",
      code: '<p tabindex="0">Prices</p>',
      output:
        "page.html:1:4: error [html-noninteractive-tabindex] The HTML element p is non-interactive. Do not use tabindex.",
    },
    fix: ["Remove the attribute."],
    notes: [
      "The rule is off in the recommended preset and an error in strict. Turn it on under `[rules]` in `rasp.toml`.",
    ],
  },
  "html-positive-tabindex": {
    flags: [
      "A `tabindex` above 0. It moves the element before all others, so the order of the keyboard no longer follows the page.",
    ],
    example: {
      path: "page.html",
      code: '<button type="button" tabindex="3">Save</button>',
      output:
        "page.html:1:32: error [html-positive-tabindex] Avoid positive values for the tabindex attribute.",
    },
    fix: ["Use `0` and put the elements into the right order."],
    notes: [
      "The rule is off in the recommended preset and an error in strict. Turn it on under `[rules]` in `rasp.toml`.",
    ],
  },
  "html-redundant-alt": {
    flags: [
      "The words `image`, `photo` and `picture` in an `alt` text. Screen readers already say that it is an image.",
    ],
    example: {
      path: "page.html",
      code: '<img src="tea.png" alt="photo of tea">',
      output:
        'page.html:1:24: error [html-redundant-alt] Avoid the words "image", "picture", or "photo" in img element alt text.',
    },
    fix: ["Describe what the image shows."],
    notes: [
      "The rule is off in the recommended preset and an error in strict. Turn it on under `[rules]` in `rasp.toml`.",
    ],
  },
  "html-redundant-roles": {
    flags: [
      "A role that the element has by itself, such as `button` on `<button>`.",
    ],
    example: {
      path: "page.html",
      code: '<button type="button" role="button">Save</button>',
      output:
        "page.html:1:23: error [html-redundant-roles] Using the role attribute 'button' on the 'button' element is redundant.",
    },
    fix: ["Remove the role."],
    options: [
      {
        flag: "ignore_elements",
        text: "A list of elements that may repeat their role.",
      },
    ],
    notes: [
      "The rule is off in the recommended preset and an error in strict. Turn it on under `[rules]` in `rasp.toml`.",
    ],
  },
  "html-restricted-elements": {
    flags: [
      "Elements that you list under `elements`, each with the reason that the message gives. Without that list the rule finds nothing.",
    ],
    example: {
      path: "page.html",
      code: "<center>Prices</center>",
      output:
        "page.html:1:2: error [html-restricted-elements] The center element is restricted in this project.",
      legend:
        'The example sets `elements = { center = "Use CSS to center text." }` for the rule.',
    },
    fix: ["Use what the message names."],
    options: [
      {
        flag: "elements",
        text: "A table of element names, each with the message to show.",
      },
    ],
    notes: [
      "The rule is off in every preset. Turn it on under `[rules]` in `rasp.toml`.",
    ],
  },
  "html-script-url": {
    flags: [
      "Links to `javascript:` addresses. They run text as code, which a strict content policy forbids.",
    ],
    example: {
      path: "page.html",
      code: '<a href="javascript:open()">Prices</a>',
      output:
        "page.html:1:4: error [html-script-url] Avoid using javascript: URLs, as they can be a security risk.",
    },
    fix: ["Use a `<button>` with a handler."],
    notes: [
      "The rule is off in the recommended preset and an error in strict. Turn it on under `[rules]` in `rasp.toml`.",
    ],
  },
  "html-semantic-elements": {
    flags: [
      'A role where HTML has an element for it, such as `<div role="navigation">`.',
    ],
    example: {
      path: "page.html",
      code: '<div role="navigation">Prices</div>',
      output:
        "page.html:1:6: error [html-semantic-elements] The elements with this role can be changed to semantic elements.",
    },
    fix: ["Use the element."],
    notes: [
      "The rule is off in the recommended preset and an error in strict. Turn it on under `[rules]` in `rasp.toml`.",
    ],
  },
  "html-static-element-interactions": {
    flags: [
      "Handlers on elements without a meaning, such as `<div>` and `<span>`, that have no role.",
    ],
    example: {
      path: "page.html",
      code: '<div onclick="open()">Prices</div>',
      output:
        "page.html:1:1: error [html-static-element-interactions] Unexpected event handler on static element.",
    },
    fix: ["Use a `<button>` or a link."],
    notes: [
      "The rule is off in the recommended preset and an error in strict. Turn it on under `[rules]` in `rasp.toml`.",
    ],
  },
  "html-svg-without-title": {
    flags: ["`<svg>` drawings without a name for screen readers."],
    example: {
      path: "page.html",
      code: '<svg><path d="M0 0"></path></svg>',
      output:
        "page.html:1:1: error [html-svg-without-title] Alternative text title element cannot be empty",
    },
    fix: [
      'Add a `<title>` or `aria-label`, or hide a decoration with `aria-hidden="true"`.',
    ],
    notes: [
      "The rule is off in the recommended preset and an error in strict. Turn it on under `[rules]` in `rasp.toml`.",
    ],
  },
  "html-sync-scripts": {
    flags: [
      "`<script src>` without `async` or `defer`. The page waits until the script has loaded and run.",
    ],
    example: {
      path: "page.html",
      code: '<script src="/shop.js"></script>',
      output:
        "page.html:1:1: error [html-sync-scripts] Unexpected synchronous script.",
    },
    fix: ['Add `defer` or `async`, or `type="module"`.'],
    notes: [
      "The rule is off in every preset. Turn it on under `[rules]` in `rasp.toml`.",
    ],
  },
  "html-syntax": {
    flags: [
      "Pages that rasp cannot read, for example because of template tags inside of a tag or a missing end tag. The other `html-` rules cannot check such a page, so this rule comes with them: as soon as one `html-` rule is on for a page, it is a warning. The `css-` rules report a page here as well when they cannot find its styles.",
      "A comment for another rule, and a `rasp-ignore` comment without a name, do not hide it.",
    ],
    example: {
      path: "page.html",
      code: '<div {% if sale %}class="sale"{% endif %}>Tea</div>',
      output:
        "page.html:1:6: warning [html-syntax] a page with template tags such as `{{ }}` is not checked, because of invalid HTML: Expected an attribute but instead found '{% if sale %}class=\"sale\"{% endif %}>Tea'.",
    },
    fix: [
      "Fix the page at the reported position, or leave it out of the rules.",
    ],
    notes: [
      'Set `html-syntax = "error"` under `[rules]` in `rasp.toml` to fail on such a page.',
      'With `html-syntax = "off"`, or a `rasp-ignore html-syntax` comment, the page counts as skipped: the summary names it as not checked in full, and a run with `--strict` fails.',
    ],
  },
  "html-valid-anchor": {
    flags: [
      "Links without an address, with an address that leads nowhere such as `#`, and links that are really buttons.",
    ],
    example: {
      path: "page.html",
      code: '<a href="#">Prices</a>',
      output:
        "page.html:1:4: error [html-valid-anchor] Provide a valid value for the attribute href.",
    },
    fix: ["Add the address, or use a `<button>`."],
    notes: [
      "The rule is off in the recommended preset and an error in strict. Turn it on under `[rules]` in `rasp.toml`.",
    ],
  },
  "html-valid-aria-props": {
    flags: ["`aria-` attributes that do not exist, mostly typing mistakes."],
    example: {
      path: "page.html",
      code: '<input type="text" aria-labell="Name">',
      output:
        "page.html:1:20: error [html-valid-aria-props] The element contains an invalid ARIA attribute.",
    },
    fix: ["Correct the name."],
    notes: [
      "The rule is off in the recommended preset and an error in strict. Turn it on under `[rules]` in `rasp.toml`.",
    ],
  },
  "html-valid-aria-role": {
    flags: [
      "Roles that do not exist, and roles that only describe a class of roles.",
    ],
    example: {
      path: "page.html",
      code: '<div role="range">Tea</div>',
      output:
        "page.html:1:1: error [html-valid-aria-role] Enforce that elements with ARIA roles must use a valid, non-abstract ARIA role.",
    },
    fix: ["Correct the role. List others under `allow_invalid_roles`."],
    options: [
      {
        flag: "allow_invalid_roles",
        text: "A list of roles that stay allowed.",
      },
      {
        flag: "ignore_non_dom",
        text: "`true` skips elements that HTML does not have.",
      },
    ],
    notes: [
      "The rule is off in the recommended preset and an error in strict. Turn it on under `[rules]` in `rasp.toml`.",
    ],
  },
  "html-valid-aria-values": {
    flags: ["`aria-` attributes with a value that they do not take."],
    example: {
      path: "page.html",
      code: '<span role="checkbox" aria-checked="maybe">Tea</span>',
      output:
        "page.html:1:23: error [html-valid-aria-values] The value of the ARIA attribute aria-checked is not correct.",
    },
    fix: ["Use one of the values that the message names."],
    notes: [
      "The rule is off in the recommended preset and an error in strict. Turn it on under `[rules]` in `rasp.toml`.",
    ],
  },
  "html-valid-autocomplete": {
    flags: ["Values of `autocomplete` that browsers do not know."],
    example: {
      path: "page.html",
      code: '<input type="text" autocomplete="nme">',
      output:
        "page.html:1:20: error [html-valid-autocomplete] Use valid values for the autocomplete attribute.",
    },
    fix: [
      "Use one of the names that the HTML standard lists, such as `email`.",
    ],
    options: [
      {
        flag: "input_components",
        text: "Elements that are checked like `<input>`.",
      },
    ],
    notes: [
      "The rule is off in the recommended preset and an error in strict. Turn it on under `[rules]` in `rasp.toml`.",
    ],
  },
  "html-valid-lang": {
    flags: ["Values of `lang` that are not a language."],
    example: {
      path: "page.html",
      code: '<html lang="lorem"><body>Tea</body></html>',
      output:
        "page.html:1:12: error [html-valid-lang] Provide a valid value for the lang attribute.",
    },
    fix: ["Use a code such as `en` or `pt-BR`."],
    notes: [
      "The rule is off in the recommended preset and an error in strict. Turn it on under `[rules]` in `rasp.toml`.",
    ],
  },
  "json-duplicate-dependencies": {
    flags: [
      "A package that `package.json` names in two groups, or twice in one. Which version is installed then depends on the package manager.",
    ],
    example: {
      path: "package.json",
      code: '{\n  "dependencies": { "till": "1.0.0" },\n  "devDependencies": { "till": "1.0.0" }\n}',
      output:
        'package.json:3:24: error [json-duplicate-dependencies] The dependency "till" is also listed under devDependencies.',
    },
    fix: ["Keep the entry in the group where it belongs."],
    notes: [
      "The rule is off in every preset. Turn it on under `[rules]` in `rasp.toml`.",
    ],
  },
  "json-empty-object-keys": {
    flags: [
      "An empty text as the name of a key, mostly left behind after an edit.",
    ],
    example: {
      path: "prices.json",
      code: '{ "": 3 }',
      output:
        "prices.json:1:3: error [json-empty-object-keys] Unexpected empty object key.",
    },
    fix: ["Give the key a name, or remove it."],
    notes: [
      "The rule is off in every preset. Turn it on under `[rules]` in `rasp.toml`.",
    ],
  },
  "json-required-scripts": {
    flags: [
      "A `package.json` that lacks one of the scripts in `required_scripts`, also one without any scripts. Without that list the rule finds nothing.",
    ],
    example: {
      path: "package.json",
      code: '{\n  "scripts": { "build": "tsc" }\n}',
      output:
        "package.json:2:3: error [json-required-scripts] The required script test is missing from package.json.",
      legend: 'The example sets `required_scripts = ["test"]` for the rule.',
    },
    fix: ["Add the script."],
    options: [
      {
        flag: "required_scripts",
        text: "The scripts that every `package.json` needs.",
      },
    ],
    notes: [
      "The rule is off in every preset. Turn it on under `[rules]` in `rasp.toml`.",
    ],
  },
  "json-untrusted-licenses": {
    flags: [
      "Installed packages whose `package.json` names no license, an unknown one, or one that your settings refuse. Packages that are not installed are not checked, and neither are packages behind a link in `node_modules`, such as those of a workspace or of pnpm. Biome 2.6.4 leaves them out as well.",
    ],
    example: {
      path: "package.json",
      code: '{\n  "dependencies": { "till": "1.0.0" }\n}',
      output:
        "package.json:2:21: error [json-untrusted-licenses] The dependency till in dependencies has a denied license: GPL-3.0-only.",
      legend: 'The example sets `deny = ["GPL-3.0-only"]` for the rule.',
    },
    fix: [
      "Use another package, or add its license to `allow` after you have read it.",
    ],
    options: [
      {
        flag: "allow",
        text: "Licenses that are allowed even if SPDX does not list them or a `require_` setting refuses them. `deny` counts more.",
      },
      { flag: "deny", text: "Licenses that are refused." },
      {
        flag: "ignore_deprecated",
        text: "`true` accepts names of licenses that SPDX no longer recommends.",
      },
      {
        flag: "require_fsf_libre",
        text: "`true` refuses licenses that the FSF does not call free.",
      },
      {
        flag: "require_osi_approved",
        text: "`true` refuses licenses that the OSI has not approved.",
      },
    ],
    notes: [
      "The rule is off in every preset. Turn it on under `[rules]` in `rasp.toml`.",
    ],
  },
};
