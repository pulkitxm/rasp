# Markdown: the blocks inside a definition stay there

Hugo, Jekyll, PHP Markdown Extra and Pandoc read `: text` below a term as its definition, and indented blocks below it as a part of it. Prettier 3.10.3 does not know definitions. It moves those blocks to the first column, which takes them out of the definition. rasp prints a definition with indented blocks below it as written. That includes a line with a tag such as `<br>` directly below a list in it.

With the source:

```text
term
: def

  second paragraph
```

Prettier prints the following, rasp keeps the source:

```text
term
: def

second paragraph
```
