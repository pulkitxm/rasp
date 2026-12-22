# Divergences

Places where `rasp fmt` deliberately prints something other than the formatter it otherwise matches, because matching it would change what the code does or renders.

## Astro: text inside a component keeps its edge whitespace

prettier-plugin-astro 1.1.2 lays out a component's direct text like element text: it drops whitespace at the edges and joins lines. Astro passes that text to the component's slot as written, so the plugin's layout changes the rendered page. rasp keeps a line break wherever the source has whitespace at an edge, and keeps text glued to a tag glued.

With a component `I` that renders `<em><slot /></em>`, and the source:

```text
<p>Read the<I>
  docs
</I>today.</p>
```

which renders `<p>Read the<em>\n  docs\n</em>today.</p>` and reads "Read the docs today.":

prettier-plugin-astro prints the following, which renders `<p>Read the<em>docs</em>today.</p>` and reads "Read thedocstoday.":

```text
<p>
  Read the<I>docs</I>today.
</p>
```

rasp prints the following, which renders `<p>Read the<em>\n    docs\n  </em>today.</p>` and still reads "Read the docs today.":

```text
<p>
  Read the
  <I>
    docs
  </I>
  today.
</p>
```

Checked with `astro build` on Astro 7.4.14.

## Markdown: a code span line that would open a block stays indented

Prettier 3.10.3 prints the later lines of a code span without the indentation of the list or quote around it, so each run moves such a line further to the left. Once it is far enough left, a line that starts like a list item, a heading or another block is no longer part of the code span. rasp keeps the indentation of those lines and moves the others where repeated runs of Prettier put them.

With the source:

```text
- a `b(
      - c)` d
```

which renders one item, Prettier prints the following on its second run, which renders a list inside the item:

```text
- a `b(
  - c)` d
```

rasp prints the source as it is.

## MDX: a file is never formatted into something MDX reads differently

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
- The printed file is the one a second run leaves alone. prettier needs several runs for some files.
- A file that MDX 3 cannot read, such as one with an unclosed component, is left as it was.

Checked with remark-mdx 3.1.1.
