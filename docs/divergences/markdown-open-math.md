# Markdown: a math block without an end gets none

Prettier 3.10.3 reads a line with only `$$` as the start of a math block that runs to the end of its quote, its list item or the file, and writes a second `$$` there. On GitHub, and wherever `$$` has no meaning, the new line is text on the page. rasp adds no `$$`. When the block is cut off because its next lines lack the `>` or the indent, rasp prints the quote or list and the text directly below it as written.

With the source:

```text
> $$
a
$$
```

Prettier prints the following, rasp keeps the source:

```text
> $$
> $$

a

$$

$$
```
