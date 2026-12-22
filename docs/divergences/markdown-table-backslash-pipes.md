# Markdown: a pipe after two backslashes stays in its cell

GitHub and markdown-it read a `|` after any backslash as part of the cell. Prettier counts the backslashes, so it splits the cell at `\\|` and puts spaces there. On GitHub the text then moves to the next column and the last cell of the row is cut off.

With the source:

```text
| x        | y |
| -------- | - |
| `a\\|b` | c |
```

Prettier 3.10.3 prints:

```text
| x    | y   |
| ---- | --- |
| `a\\ | b`  | c   |
```

rasp prints:

```text
| x        | y   |
| -------- | --- |
| `a\\|b` | c   |
```
