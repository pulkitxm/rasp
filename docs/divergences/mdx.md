# MDX: a file is never formatted into something MDX reads differently

prettier 3.10.3 reads `.mdx` with an MDX 1 parser, where a blank line ends a JSX block and single-line and multi-line components mean the same. MDX 2 and 3 read both differently, so prettier's output can change the page or stop it from compiling. rasp prints what prettier prints, then reads the source and the result as MDX 3. When they differ, the JSX blocks that cause it stay as written. When that is not enough, the whole file stays as it was, with a note such as `warning: page.mdx was left unformatted: formatting it would change what MDX reads`, and the exit code does not change.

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

rasp also differs from prettier in these cases:

- An explicit `{" "}` between two elements that stand alone is kept. prettier replaces it with a plain space or a line break, which MDX 2 and 3 drop there.
- A `{/* comment */}` over several lines is kept as written. prettier reads it as text, so `*/` becomes `_/` or `\*/` and the file no longer compiles.
- Backslashes in the label of a link definition are printed as written. prettier adds another one on every run.
- A list stays as tight or as loose as MDX 2 and 3 read it, as in a Markdown file. prettier drops a blank line between two items when it holds spaces, and adds one between all items when only a nested item has one, which removes or adds the `<p>` in every item.
- The printed file is the one a second run leaves alone. prettier needs several runs for some files.
- A file that MDX 3 cannot read, such as one with an unclosed component, is left as it was.

Checked with remark-mdx 3.1.1.
