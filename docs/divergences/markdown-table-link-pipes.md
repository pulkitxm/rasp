# Markdown: a pipe in a link of a table cell stays escaped

A `|` inside a table cell needs a backslash, also in the address or the title of a link. Prettier 3.10.3 drops that backslash, so the next reader of the file ends the cell in the middle of the link.

With the source:

```md
| Type                            | Required |
| ------------------------------- | -------- |
| [a\|b](/types/a\|b.html "c\|d") | yes      |
```

Prettier prints the following, where the link is gone and the row has four cells:

```text
| Type                          | Required |
| ----------------------------- | -------- |
| [a\|b](/types/a|b.html "c|d") | yes      |
```

rasp prints:

```md
| Type                            | Required |
| ------------------------------- | -------- |
| [a\|b](/types/a\|b.html "c\|d") | yes      |
```
