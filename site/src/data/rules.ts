import type { Block, Option } from "./markup";

export type RuleDoc = {
  flags: Block[];
  fix: Block[];
  options?: Option[];
  optionExample?: string;
  notes?: string[];
};

const log = "console.log";
const keyHeader = "-----BEGIN " + "PRIVATE KEY-----";

export const ruleDocs: Record<string, RuleDoc> = {
  "no-em-dash": {
    flags: [
      "Every em-dash character (U+2014) in any text file: code, strings, comments, Markdown, YAML and the rest. Em-dashes often arrive from pasted prose and read badly in plain text, so many teams ban them outright.",
    ],
    fix: [
      "`rasp --fix` replaces each em-dash with a comma and a space, and removes the spaces that surrounded it. `Fast <U+2014> and small.` becomes `Fast, and small.` and `End<U+2014>here.` becomes `End, here.` Read the result: a colon or a new sentence is sometimes the better choice.",
      "Only prose is changed: comments, sentences in Markdown, and plain paragraphs in `.txt`, `.rst` and `.adoc` files and in files such as `README` and `AUTHORS`. An em-dash in a string, in JSON, YAML, TOML, CSV or HTML, in Markdown front matter, code, math, an HTML tag, a link target or a heading, in a table, a code example or an indented block of a text file, next to other punctuation or at the edge of a line is reported and left for you, since a program or a link may depend on it. So is one inside quotes or backticks, between two numbers, next to a path, in a run of dashes, in a comment that a program reads, and in a paragraph that may not be English, where a comma can change what the sentence says.",
    ],
    notes: [
      "The en-dash (U+2013) and the hyphen are not flagged.",
      'The rule is a warning in the recommended preset. Set it to `"error"` to fail CI on it.',
      'With `preset = "strict"`, with a level for `no-em-dash` in `rasp.toml` or with `--rule no-em-dash`, the rule also reads three kinds of files that rasp otherwise passes over: lockfiles, `.dat` files that hold text, and the target of a symbolic link, which is reported under the name of the link. These are never changed. To leave one out, name it in `[files] exclude`.',
    ],
  },
  "no-comments": {
    flags: [
      "Every comment in every language rasp can lex: line comments, block comments, doc comments, HTML comments and shell or Python `#` comments. It is off in the recommended preset and an error in strict.",
      "In HTML, Vue, Svelte, Astro and SVG files it reads the `<script>` and `<style>` blocks as well as the markup. Lua, Dart, Scala, Groovy, Erlang, Elixir, Lisp, Nim, Julia, R, CMake, GraphQL, Zig, Haskell and Protocol Buffers are read too; in these, except in Lua, rasp stops at a line it cannot read for certain, such as the start of a text over several lines, and reports nothing after it. In `.gitignore` and other ignore files, and in `.env` and `.dev.vars` files with their variants such as `.dev.vars.example`, every `#` comment counts. INI files are left out.",
      "In the workflows of GitHub, Gitea and Forgejo and in an `action.yml` it also reads the blocks under `run:` in the language of their `shell:`, or of the one that `defaults:` sets for the job or the workflow, and the block under `script:` of an action: JavaScript for `actions/github-script`, shell for the others. A block for a shell that rasp does not know, such as `cmd`, is left out. Text between JSX tags is no comment, also when it starts with `//`.",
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
          "The `--> statement-breakpoint` line that drizzle needs in a migration.",
          "Generated-file banners such as `Code generated ... DO NOT EDIT.`",
          "Markers of other languages: `--!strict`, `luacheck:`, `stylua:` and `selene:` in Lua, `ignore:` in Dart, `scalafmt:`, `credo:`, `cmake-format:` and `clang-format`.",
        ],
      },
    ],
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
      "`rasp check --rule no-comments` runs the rule even while it is off, at the level of the `strict` preset.",
      "To keep a few comments in one folder, turn the rule off there with an `[[overrides]]` entry.",
    ],
  },
  secrets: {
    flags: [
      "Strings that look like live credentials: AWS access keys (`AKIA` and `ASIA`), GitHub tokens (`ghp_`, `gho_`, `ghu_`, `ghs_`, `ghr_` and `github_pat_`), GitLab `glpat-` tokens, Slack `xox` tokens, Stripe live keys, Google API keys, npm tokens, Cloudflare API tokens, JSON web tokens, PEM private keys and several other hosted API key formats.",
      "In `.env` and `.dev.vars` files with their variants, also a value without a known format: one of at least 16 letters, digits and signs that looks random, under a name such as `SESSION_SECRET`, `DB_PASSWORD` or `API_TOKEN`. Names with `PUBLIC`, `PUBLISHABLE` or `ANON`, references such as `${OTHER}` and placeholders such as `your-token-here` are left alone.",
    ],
    fix: [
      "Rotate the credential first: once it was committed, assume it leaked. Then remove it from the file, load it from the environment or a secret store, and rewrite git history if the repository is public.",
    ],
    notes: [
      "Every output masks the matched value wherever it shows the source line, in every format, the agent hook, MCP, the result cache and the excerpts `rasp lint` shows for the external linters: the first 4 characters stay and the rest become `*`, so the column and the caret still line up. A line flagged by another rule is masked the same way. After a private key header or the start of such a key, everything up to the end marker or the end of the line is masked. A later line of a key block is not masked when another rule reports it. In a file with credentials, such as `.env`, `.netrc` or a key, rasp shows no source line for the other rules at all.",
      "Test fixtures that need a key-shaped string can use a `rasp-ignore secrets` comment on the line, or an `[[overrides]]` entry for the fixtures folder.",
      `A PEM block is reported on its \`${keyHeader}\` line. So is a key with short lines, or one that code joins from several strings. A key that stands apart from its header, as in a constant that code puts between the two markers later, is reported on its own line when the header is in the same file and the text starts like an RSA, EC, Ed25519, PKCS#8, OpenSSH or PGP key or follows a \`DEK-Info\` field, on one line or cut into lines of the same length. A PEM block written in base64, as in a Kubernetes Secret, is reported where the base64 starts. The header alone, as in the placeholder of a form or in a sentence, is no secret and is not reported.`,
      "Documented examples and placeholders are no secrets and are not reported: an AWS key that ends in `EXAMPLE`, the example tokens of the GitHub documentation, a token of words only such as `xoxb-your-bot-token`, and a token filled up with one character. So is a JSON web token that is public by design: one with the role `anon`, the demo with the subject `1234567890`, or a key that every local Supabase starts with, with the issuer `supabase-demo`. Every output still masks them.",
      "A Cloudflare token without the prefix `cfut_`, `cfat_` or `cfk_` has no format of its own, so it is found only behind a name that holds `cloudflare` or starts with `CF_` and that ends in `token` or `key`.",
      "Outside of `.env` and `.dev.vars` files the rule matches fixed patterns only, so a random password with no known prefix is not found there.",
    ],
  },
  "conflict-markers": {
    flags: [
      "Lines that start with a git conflict marker: `<<<<<<<` followed by a space or the end of the line, `>>>>>>> ` and `||||||| `. The `=======` separator alone is not reported, because it is also a valid Markdown heading underline.",
    ],
    fix: [
      "Finish the merge: keep the right side, delete the markers and the other side, and test again.",
    ],
  },
  "invisible-unicode": {
    flags: [
      "Bidirectional control characters (U+202A to U+202E and U+2066 to U+2069), zero-width characters (U+200B to U+200D, U+2060), the byte order mark when it is not the first character, and the soft hyphen (U+00AD). These can make code read differently from how it runs, the attack known as Trojan Source.",
      "Characters that a text needs are left alone: joiners (U+200C and U+200D) next to a letter of a script that uses them, such as Arabic, Persian, Hindi or Bengali, a joiner between two emoji, and the zero-width space next to a letter of a script written without spaces, such as Thai or Khmer.",
    ],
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
    fix: [
      "`rasp --fix` rewrites CRLF to LF. A CRLF inside a string or a heredoc is reported and left for you in a language that keeps it in the value, such as shell, PHP, C# and SQL, and so is one in a file that rasp cannot read with certainty.",
      "To stop CRLF coming back, add `* text=auto eol=lf` to `.gitattributes` or set `core.autocrlf` on Windows machines.",
    ],
    notes: [
      "`rasp check --rule no-crlf` runs the rule even while it is off, at the level of the `strict` preset.",
      "Turn it off for other files that must keep CRLF with an `[[overrides]]` entry.",
    ],
  },
  "max-lines": {
    flags: [
      "Files longer than a line budget. A final newline does not count as an extra line. Off in recommended and a warning in strict.",
    ],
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
      "`rasp check --rule max-lines` runs the rule even while it is off, at the level of the `strict` preset.",
    ],
  },
  "max-file-size": {
    flags: [
      "Text files larger than a byte budget. Large files slow every tool down and are often generated output that should not be committed. The other rules still read a file over the budget, up to 10 MiB. With the rule off, a file over 10 MiB is counted as skipped.",
      "`rasp check --rule max-file-size` measures every other file too, such as images, archives and lock files, and leaves out the files that Git LFS keeps. The pre-commit hook `check-added-large-files` becomes this command.",
    ],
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
      "Comments and trailing commas are allowed in files whose tool reads them: `appsettings*.json`, `api-extractor*.json`, `tsconfig-*.json`, `cspell.json`, `.cspell.json`, `cspell.config.json`, `typedoc.json`, `.mocharc.json`, `.oxfmtrc.json`, `asv.conf.json`, `bundleconfig.json`, `nx.json`, `launchSettings.json` and the files of a `.zed` folder. Any other mistake in them is reported. In a file that starts with front matter, a page that a site builds, only the JSON behind it is checked, and nothing when a template such as `{{ page.url }}` fills it in.",
      "A file with a byte that is not UTF-8, such as one in Latin-1, is reported, because JSON has to be UTF-8. A file in UTF-16 with a byte order mark is read as text.",
    ],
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
    fix: [
      "Keep the entry that is meant and remove the other, or give one of them another name.",
    ],
  },
  "toml-syntax": {
    flags: [
      "`.toml` files that do not parse, also because of a byte that is not UTF-8. A template is checked without its `{{ }}` and `{% %}` tags.",
    ],
    fix: ["Fix the syntax at the reported position."],
  },
  "lockfile-conflict": {
    flags: [
      "Directories that hold lockfiles from more than one JavaScript package manager: `package-lock.json` or `npm-shrinkwrap.json` (npm), `pnpm-lock.yaml`, `yarn.lock` and `bun.lock` or `bun.lockb`. Two lockfiles mean two tools disagree on what gets installed. The finding is reported on the `package.json` of that directory, or on its first lockfile when the directory has no `package.json`.",
    ],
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
    fix: [
      "Do the work, or move it to your issue tracker and delete the marker.",
    ],
    notes: [
      "`rasp check --rule todo-comments` runs the rule even while it is off, at the level of the `strict` preset.",
    ],
  },
  "no-smart-quotes": {
    flags: [
      "Curly quotes (U+2018, U+2019, U+201C and U+201D) in code files. They usually come from a word processor or chat and break string literals. Markdown, JSON, TOML, YAML and plain text files are skipped, since curly quotes are fine in prose.",
    ],
    fix: [
      "`rasp --fix` replaces single curly quotes with `'` and double curly quotes with `\"`. Only code in which a curly quote is always an error is changed: JavaScript, TypeScript, Python, Rust, Go, Java, Kotlin, Swift, C, C++ and C#, and comments. Curly quotes inside a string, in JSX and HTML text, or in a language where they are part of a word, such as shell, PHP and CSS, are reported and left for you.",
    ],
    notes: [
      "`rasp check --rule no-smart-quotes` runs the rule even while it is off, at the level of the `strict` preset.",
    ],
  },
  "css-baseline": {
    flags: [
      "Properties, values, at-rules, functions, media features and selectors that not every current browser has supported for at least 30 months. What stands inside of `@supports` is not reported.",
    ],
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
  },
  "css-deprecated-media-type": {
    flags: [
      "Media types such as `tv` and `handheld` were removed from CSS. Browsers still read them, but they never match, so the styles inside are dead.",
    ],
    fix: [
      "Use `screen`, `print` or `all`, or ask for a feature such as `(width < 600px)`.",
    ],
    options: [
      { flag: "allow", text: "A list of media types that stay allowed." },
    ],
  },
  "css-descending-specificity": {
    flags: [
      "A selector that comes after a stronger one for the same element. The later rule looks as if it wins, but the earlier one does.",
    ],
    fix: ["Write the weaker selector first."],
  },
  "css-duplicate-at-import-rules": {
    flags: ["The same file in two `@import` rules with the same conditions."],
    fix: ["Remove one of them."],
  },
  "css-duplicate-custom-properties": {
    flags: [
      "A custom property that one block sets twice. Only the last value counts.",
    ],
    fix: ["Remove the value that is not meant."],
  },
  "css-duplicate-font-names": {
    flags: [
      "A font that stands twice in one list. The second one can never be used.",
    ],
    fix: ["Remove the second one."],
  },
  "css-duplicate-properties": {
    flags: [
      "A property that one block sets twice. Only the last value counts.",
    ],
    fix: [
      "Remove the value that is not meant. A fallback for older browsers belongs into `@supports`.",
    ],
  },
  "css-duplicate-selectors": {
    flags: [
      "The same selector twice in one file, so the styles of one element are in two places.",
    ],
    fix: ["Join the two blocks."],
  },
  "css-duplicate-selectors-keyframe-block": {
    flags: [
      "The same step twice in one `@keyframes`. One of them is often a typing mistake.",
    ],
    fix: ["Give the step its own name, or join the two."],
  },
  "css-empty-block": {
    flags: [
      "A block without a declaration, often left behind after an edit. A block that holds a comment is not reported.",
    ],
    fix: ["Remove it."],
  },
  "css-empty-source": {
    flags: ["A `.css` file without a rule."],
    fix: ["Remove the file, and the lines that load it."],
    options: [
      {
        flag: "allow_comments",
        text: "`true` allows a file that holds only comments.",
      },
    ],
  },
  "css-excessive-selector-classes": {
    flags: [
      "Selectors with more classes than `max_classes`. They are hard to read and hard to overrule.",
    ],
    fix: ["Use fewer classes, or split the selector."],
    options: [
      {
        flag: "max_classes",
        text: "The most classes that one selector may have. Without it the rule reports nothing.",
      },
    ],
  },
  "css-generic-font-names": {
    flags: [
      "A list of fonts that does not end in a generic family. When none of the fonts is installed, the browser picks one by itself.",
    ],
    fix: [
      "End the list with `sans-serif`, `serif`, `monospace` or another generic family.",
    ],
  },
  "css-important-in-keyframe": {
    flags: [
      "`!important` inside of `@keyframes`. Browsers ignore the whole declaration.",
    ],
    fix: ["Remove `!important`."],
  },
  "css-important-styles": {
    flags: [
      "Every `!important`. It wins over all other rules, so the next change needs another one.",
    ],
    fix: ["Use a stronger selector or a cascade layer."],
  },
  "css-invalid-direction-in-linear-gradient": {
    flags: [
      "A direction that `linear-gradient()` does not know, such as `top` without `to`. Browsers drop the declaration.",
    ],
    fix: [
      "Write `to top`, `to bottom left` and so on, or an angle such as `45deg`.",
    ],
  },
  "css-invalid-grid-areas": {
    flags: [
      "Rows of `grid-template-areas` that do not have the same number of cells, empty rows, and areas that are not rectangles. Browsers drop the declaration.",
    ],
    fix: ["Give each row the same number of cells. A `.` is an empty cell."],
  },
  "css-invalid-position-at-import-rule": {
    flags: ["An `@import` after another rule. Browsers ignore it."],
    fix: ["Move it to the top of the file."],
  },
  "css-irregular-whitespace": {
    flags: [
      "White space that is not a plain space, tab or line break, such as a vertical tab or a no-break space, outside of strings and comments.",
    ],
    fix: ["Write a plain space."],
  },
  "css-missing-var-function": {
    flags: [
      "The name of a custom property as a value without `var()`. Browsers drop the declaration.",
    ],
    fix: ["Write `var(--name)`."],
  },
  "css-shorthand-property-overrides": {
    flags: [
      "A shorthand such as `margin` after a longer property such as `margin-top` in the same block. It sets the longer one again, so that line does nothing.",
    ],
    fix: ["Write the shorthand first."],
  },
  "css-unknown-at-rules": {
    flags: [
      "At-rules that are not part of CSS, mostly typing mistakes. The at-rules of Tailwind CSS 4, such as `@apply`, `@theme` and `@utility`, are known. Older ones, such as `@tailwind` and `@screen`, are not.",
    ],
    fix: ["Correct the name. List at-rules of other tools under `ignore`."],
    options: [
      {
        flag: "ignore",
        text: "A list of at-rules that count as known, without the `@`.",
      },
    ],
  },
  "css-unknown-function": {
    flags: ["Functions that are not part of CSS, mostly typing mistakes."],
    fix: ["Correct the name. List functions of other tools under `ignore`."],
    options: [
      {
        flag: "ignore",
        text: "A list of functions that count as known, without the brackets.",
      },
    ],
  },
  "css-unknown-media-feature-name": {
    flags: [
      "Media features that are not part of CSS. The query never matches.",
    ],
    fix: ["Correct the name."],
  },
  "css-unknown-property": {
    flags: [
      "Properties that are not part of CSS, mostly typing mistakes. Custom properties such as `--gap` and properties with a prefix such as `-webkit-` are not reported.",
    ],
    fix: ["Correct the name. List properties of other tools under `ignore`."],
    options: [
      { flag: "ignore", text: "A list of properties that count as known." },
    ],
  },
  "css-unknown-pseudo-class": {
    flags: [
      "Pseudo-classes that are not part of CSS. Browsers drop the whole rule.",
    ],
    fix: [
      "Correct the name. List pseudo-classes of other tools under `ignore`.",
    ],
    options: [
      {
        flag: "ignore",
        text: "A list of pseudo-classes that count as known, without the colon.",
      },
    ],
  },
  "css-unknown-pseudo-element": {
    flags: [
      "Pseudo-elements that are not part of CSS. Browsers drop the whole rule.",
    ],
    fix: [
      "Correct the name. List pseudo-elements of other tools under `ignore`.",
    ],
    options: [
      {
        flag: "ignore",
        text: "A list of pseudo-elements that count as known, without the colons.",
      },
    ],
  },
  "css-unknown-type-selector": {
    flags: [
      "Selectors for elements that HTML, SVG and MathML do not have. Names with a hyphen are custom elements and are not reported.",
    ],
    fix: ["Correct the name, or write a class."],
  },
  "css-unknown-unit": {
    flags: ["Units that are not part of CSS. Browsers drop the declaration."],
    fix: ["Correct the unit."],
  },
  "css-unmatchable-anb-selector": {
    flags: [
      "A formula in `:nth-child()` and its relatives that matches no element, such as `0n`.",
    ],
    fix: ["Count from 1."],
  },
  "css-useless-escape-in-string": {
    flags: ["A backslash in a string before a character that needs none."],
    fix: ["`rasp --fix` removes the backslash."],
  },
  "html-access-key": {
    flags: [
      "Elements with an `accesskey` attribute. The shortcuts differ between browsers and collide with those of screen readers.",
    ],
    fix: ["Remove the attribute."],
  },
  "html-alt-text": {
    flags: [
      '`<img>`, `<area>`, `<input type="image">` and `<object>` without a text that can stand in for them.',
    ],
    fix: ['Add `alt`. Write `alt=""` for a decoration.'],
  },
  "html-ambiguous-anchor-text": {
    flags: [
      "Links whose text says nothing about where they lead, such as `click here` or `learn more`. Screen readers can list the links of a page without the text around them.",
    ],
    fix: [
      "Say in the link where it leads. Set your own list of texts with `words`.",
    ],
    options: [
      {
        flag: "words",
        text: "The texts that are reported. Your list replaces the built-in one.",
      },
    ],
  },
  "html-anchor-content": {
    flags: ["Links without content that a screen reader can read."],
    fix: ["Add text, or an image with an `alt`."],
  },
  "html-aria-activedescendant-with-tabindex": {
    flags: [
      "Elements with `aria-activedescendant` that the keyboard cannot reach.",
    ],
    fix: ['Add `tabindex="0"`.'],
  },
  "html-aria-hidden-on-focusable": {
    flags: [
      'Elements that the keyboard can reach but `aria-hidden="true"` hides from screen readers. The focus lands on something that is not announced.',
    ],
    fix: ["Remove `aria-hidden`, or take the element out of the tab order."],
  },
  "html-aria-props-for-role": {
    flags: [
      "Roles without the `aria-` attributes that they need, such as `checkbox` without `aria-checked`.",
    ],
    fix: ["Add the attribute, or use the element that has the role by itself."],
  },
  "html-aria-props-supported-by-role": {
    flags: ["`aria-` attributes that the role of the element does not have."],
    fix: ["Remove the attribute, or correct the role."],
  },
  "html-aria-unsupported-elements": {
    flags: [
      "Roles and `aria-` attributes on elements that are never shown, such as `<meta>`, `<script>` and `<style>`.",
    ],
    fix: ["Remove them."],
  },
  "html-autofocus": {
    flags: [
      "The `autofocus` attribute. It moves the focus when the page loads, so people who use a screen reader miss what comes before.",
    ],
    fix: ["Remove the attribute."],
  },
  "html-button-type": {
    flags: ["`<button>` without a `type`. In a form it then sends the form."],
    fix: ['Write `type="button"`, `submit` or `reset`.'],
  },
  "html-distracting-elements": {
    flags: [
      "`<marquee>` and `<blink>`. They are no longer part of HTML, and moving text is hard to read.",
    ],
    fix: ["Use a plain element."],
  },
  "html-duplicate-attributes": {
    flags: [
      "An attribute that one element has twice. Browsers keep the first and drop the second.",
    ],
    fix: ["Remove the one that is not meant."],
  },
  "html-focusable-interactive": {
    flags: [
      "Elements with a role such as `button` that the keyboard cannot reach.",
    ],
    fix: ['Add `tabindex="0"`, or use a `<button>`.'],
  },
  "html-header-scope": {
    flags: [
      "The `scope` attribute on anything but `<th>`. It has no meaning there.",
    ],
    fix: ["Remove it, or make the cell a `<th>`."],
  },
  "html-heading-content": {
    flags: ["Headings without content that a screen reader can read."],
    fix: ["Add text, or remove the heading."],
  },
  "html-html-lang": {
    flags: [
      "An `<html>` element without `lang`. Screen readers then guess how to pronounce the page.",
    ],
    fix: ['Add the language, such as `lang="en"`.'],
  },
  "html-iframe-sandbox": {
    flags: [
      "`<iframe>` without `sandbox`, so the page in it may do all that yours may.",
    ],
    fix: ["Add `sandbox` with the rights that the page needs."],
  },
  "html-iframe-title": {
    flags: [
      "`<iframe>` without `title`. Screen readers cannot say what it shows.",
    ],
    fix: ["Add a title."],
  },
  "html-interactive-element-to-noninteractive-role": {
    flags: [
      "Elements such as `<button>` and `<a>` with a role that hides that one can use them, such as `img`.",
    ],
    fix: ["Remove the role."],
  },
  "html-key-with-click-events": {
    flags: ["Elements with a click handler and none for the keyboard."],
    fix: ["Use a `<button>`, or add `onkeydown`, `onkeyup` or `onkeypress`."],
  },
  "html-key-with-mouse-events": {
    flags: [
      "`onmouseover` without `onfocus`, and `onmouseout` without `onblur`. What they show stays hidden from people who use the keyboard.",
    ],
    fix: ["Add the other handler."],
  },
  "html-label-without-control": {
    flags: [
      "`<label>` elements without text, or without a form control that they belong to.",
    ],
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
  },
  "html-media-caption": {
    flags: ["`<audio>` and `<video>` without a track of captions."],
    fix: ['Add `<track kind="captions">`, or `muted` when there is no sound.'],
  },
  "html-noninteractive-element-interactions": {
    flags: [
      "Handlers for clicks and keys on elements that only hold content, such as headings and list items.",
    ],
    fix: ["Put a `<button>` into the element and give it the handler."],
  },
  "html-noninteractive-element-to-interactive-role": {
    flags: [
      "Elements that only hold content with a role such as `button`. The role promises what the element does not do.",
    ],
    fix: ["Use the element that does it, such as `<button>`."],
  },
  "html-noninteractive-tabindex": {
    flags: [
      "`tabindex` on elements that one cannot use. The keyboard stops there for nothing.",
    ],
    fix: ["Remove the attribute."],
  },
  "html-positive-tabindex": {
    flags: [
      "A `tabindex` above 0. It moves the element before all others, so the order of the keyboard no longer follows the page.",
    ],
    fix: ["Use `0` and put the elements into the right order."],
  },
  "html-redundant-alt": {
    flags: [
      "The words `image`, `photo` and `picture` in an `alt` text. Screen readers already say that it is an image.",
    ],
    fix: ["Describe what the image shows."],
  },
  "html-redundant-roles": {
    flags: [
      "A role that the element has by itself, such as `button` on `<button>`.",
    ],
    fix: ["Remove the role."],
    options: [
      {
        flag: "ignore_elements",
        text: "A list of elements that may repeat their role.",
      },
    ],
  },
  "html-restricted-elements": {
    flags: [
      "Elements that you list under `elements`, each with the reason that the message gives. Without that list the rule finds nothing.",
    ],
    fix: ["Use what the message names."],
    options: [
      {
        flag: "elements",
        text: "A table of element names, each with the message to show.",
      },
    ],
  },
  "html-script-url": {
    flags: [
      "Links to `javascript:` addresses. They run text as code, which a strict content policy forbids.",
    ],
    fix: ["Use a `<button>` with a handler."],
  },
  "html-semantic-elements": {
    flags: [
      'A role where HTML has an element for it, such as `<div role="navigation">`.',
    ],
    fix: ["Use the element."],
  },
  "html-static-element-interactions": {
    flags: [
      "Handlers on elements without a meaning, such as `<div>` and `<span>`, that have no role.",
    ],
    fix: ["Use a `<button>` or a link."],
  },
  "html-svg-without-title": {
    flags: ["`<svg>` drawings without a name for screen readers."],
    fix: [
      'Add a `<title>` or `aria-label`, or hide a decoration with `aria-hidden="true"`.',
    ],
  },
  "html-sync-scripts": {
    flags: [
      "`<script src>` without `async` or `defer`. The page waits until the script has loaded and run.",
    ],
    fix: ['Add `defer` or `async`, or `type="module"`.'],
  },
  "html-valid-anchor": {
    flags: [
      "Links without an address, with an address that leads nowhere such as `#`, and links that are really buttons.",
    ],
    fix: ["Add the address, or use a `<button>`."],
  },
  "html-valid-aria-props": {
    flags: ["`aria-` attributes that do not exist, mostly typing mistakes."],
    fix: ["Correct the name."],
  },
  "html-valid-aria-role": {
    flags: [
      "Roles that do not exist, and roles that only describe a class of roles.",
    ],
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
  },
  "html-valid-aria-values": {
    flags: ["`aria-` attributes with a value that they do not take."],
    fix: ["Use one of the values that the message names."],
  },
  "html-valid-autocomplete": {
    flags: ["Values of `autocomplete` that browsers do not know."],
    fix: [
      "Use one of the names that the HTML standard lists, such as `email`.",
    ],
    options: [
      {
        flag: "input_components",
        text: "Elements that are checked like `<input>`.",
      },
    ],
  },
  "html-valid-lang": {
    flags: ["Values of `lang` that are not a language."],
    fix: ["Use a code such as `en` or `pt-BR`."],
  },
  "json-duplicate-dependencies": {
    flags: [
      "A package that `package.json` names in two groups, or twice in one. Which version is installed then depends on the package manager.",
    ],
    fix: ["Keep the entry in the group where it belongs."],
  },
  "json-empty-object-keys": {
    flags: [
      "An empty text as the name of a key, mostly left behind after an edit.",
    ],
    fix: ["Give the key a name, or remove it."],
  },
  "json-required-scripts": {
    flags: [
      "A `package.json` that lacks one of the scripts in `required_scripts`, also one without any scripts. Without that list the rule finds nothing.",
    ],
    fix: ["Add the script."],
    options: [
      {
        flag: "required_scripts",
        text: "The scripts that every `package.json` needs.",
      },
    ],
  },
  "json-untrusted-licenses": {
    flags: [
      "Installed packages whose `package.json` names no license, an unknown one, or one that your settings refuse. Packages that are not installed are not checked, and neither are packages behind a link in `node_modules`, such as those of a workspace or of pnpm. Biome 2.6.4 leaves them out as well.",
    ],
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
  },
};
