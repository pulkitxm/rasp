# MDX: a file is never formatted into something MDX reads differently

prettier 3.10.3 reads `.mdx` with an MDX 1 parser, where a blank line ends a JSX block and single-line and multi-line components mean the same. MDX 2 and 3 read both differently, so prettier's output can change the page or stop it from compiling. rasp prints what prettier prints, then reads the source and the result as MDX 3. When they differ, the JSX blocks, imports and exports that cause it stay as written. When that is not enough, the whole file stays as it was, with a note such as `warning: page.mdx was left unformatted: formatting it would change what MDX reads`, and the exit code does not change.

Text on the same line as its component gets no paragraph, text on its own line gets one. The source:

```text
<Trans>Hello <Name/>, you have {count} new messages and {rest} more to read.</Trans>
```

prettier prints the following, which wraps the text in a `<p>`. rasp leaves the block as written:

```text
<Trans>
  Hello <Name />, you have {count} new messages and {rest} more to read.
</Trans>
```

A code block with a blank line, indented inside a component:

````text
<Note>
  ```js
  start()

  stop()
  ```
</Note>
````

prettier prints the following, which moves the end of the code block and starts a second one that never ends. rasp leaves the file as it was:

````text
<Note>
  ```js
  start()

stop()

```
</Note>
```
````

An empty line inside a template. The source:

```text
export const code = `
first   line

    indented
`
```

prettier ends the export at the empty line and prints the rest as Markdown, so the string changes:

```text
export const code = `
first   line

    indented

`
```

rasp reads the export to its end, as MDX 2 and 3 do, and adds only the semicolon. The same holds for an attribute such as ``<CodeBlock code={`...`} />`` and for `{...}` between two paragraphs.

rasp also differs from prettier in these cases:

- Code in braces, such as `{t("a  b")}` or `{a * b * c}`, is code and not prose: it is not wrapped, its spaces stay, and `*` and `_` start no emphasis. prettier prints `{t("a b")}` and `{a _ b _ c}`. When such code runs over several lines, only the indentation of its lines goes, as in prettier, and not when it holds a template, a comment or a string that crosses a line.

- An underscore inside a word, as in `MAX_SIZE and _restart_`, starts no emphasis. prettier prints `MAX*SIZE and \_restart*`.
- A block that a tab indents and that holds a template keeps its tabs, because MDX 2 and 3 take them off the lines of the template. prettier replaces the tabs with spaces, which end up in the string.
- `*` and `_` next to a character outside of the basic plane, such as most emoji, stay as written, because MDX parsers do not agree on what they mean there.
- An explicit `{" "}` between two elements that stand alone is kept. prettier replaces it with a plain space or a line break, which MDX 2 and 3 drop there.
- A `{/* comment */}` over several lines is kept as written. prettier reads it as text, so `*/` becomes `_/` or `\*/` and the file no longer compiles.
- Backslashes in the label of a link definition are printed as written. prettier adds another one on every run.
- A list stays as tight or as loose as MDX 2 and 3 read it, as in a Markdown file. prettier drops a blank line between two items when it holds spaces, and adds one between all items when only a nested item has one, which removes or adds the `<p>` in every item.
- The printed file is the one a second run leaves alone. prettier needs several runs for some files.
- A file that MDX 3 cannot read, such as one with an unclosed component, is left as it was. The warning names the line, also when formatting would not have changed the file.

The code in both files is compared as a syntax tree: strings, templates, regular expressions, numbers, names and comments must have exactly the same value. Only these differences are allowed, because they do not change what the code does: quotes around the same value, semicolons, trailing commas, parentheses without meaning, quotes around a property name, `{"text"}` and `"text"` as an attribute, spaces between class names in `class` and `className`, line breaks in the text of an element where JSX drops them, and the layout of CSS and GraphQL in `css`, `styled`, `gql` and `graphql` templates. Such a template, and a code block in a language that rasp formats, may differ only when formatting both versions gives the same result.

Checked with remark-mdx 3.1.1.
