# Text that `rasp fmt` lost in the web languages

Work in progress. Every repair below is pushed, each is one commit, and each applies to 0.1.10 (`1d51d125d`) with `git cherry-pick` without a conflict.

## Faults, all present in 0.1.10

| # | Commit subject | What was lost | Meaning changes | In real projects |
| - | --- | --- | --- | --- |
| 1 | Keep the `>`, `+` or `~` at the end of a selector with an expression | In CSS inside JavaScript (`css`, `styled.x`): `${a} > { b { c: d } }` became `${a} { b { c: d } }` | Yes, other elements are styled | Rare, but valid code |
| 2 | Keep the result of a Svelte await block that shows nothing | `{#await p then value}{/await}` became `{#await p}{/await}`; `{:then value}` before `{/await}` or `{:catch}` | No, but the name is gone | Rare, half-written components |
| 3 | Keep the conditional comments around a tag between words | `a<!--[if IE]><!--><SPAN><!--<![endif]-->b</SPAN>c` lost both comments | Only for Internet Explorer 9 and older | Very rare, old pages |
| 4 | Cut an ignored conditional comment where its source ends | Behind `<!-- prettier-ignore -->`: `<!--[if   IE]>` gained `]>`, `<![endif]--!>` left a `<` | Yes, the page shows the extra signs | Very rare |
| 5 | Keep a line break in the target of a Markdown link as `&#10;` | `[x](a&#10;b)` was printed with a real line break | Yes, the link becomes text | Very rare, seen in parser tests only |
| 6 | Keep a size in srcset that is too large for a number | `9e999x` became `Infinityx` | The value is useless before and after | Seen in one browser test |
| 7 | Refuse TypeScript whose tree misses `const` or `?` | `static const a = 1` lost `const`, `(...a?: b[])` lost `?` | The code is an error in TypeScript (TS1248, TS1047); the error vanished | Rare, unfinished code |
| 8 | Refuse words of TypeScript that the parser leaves out without an error | `in constructor()` lost `in`, `import source from, { a } from "m"` lost `from` | The code is no valid code | Practically never |
| 9 | Keep the `@` of a Handlebars path with slashes | `{{@root/user}}` became `{{root/user}}`, the same in `{{#each @root/items}}` and in attributes | Yes, another value is read | The most likely one of this list: valid, documented code |
| 10 | Keep the second sign of a YAML directive that starts with `%%` | `%%a b` became `%a b` | No, both are unknown directives | Practically never |
| 11 | Refuse a file whose comment the Biome style would drop | Only with `style = "biome"`: `x = class extends // c` lost the comment, the same for `import type /* c */ { A }` and a comment in front of a body that starts with a directive | No, but the comment is gone | Rare: none in 40,000 public files |
