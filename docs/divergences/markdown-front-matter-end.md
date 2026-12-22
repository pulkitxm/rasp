# Markdown: front matter ends only at a line of its own

A page can start with a `---` line that is a rule, not front matter. Prettier 3.10.3 ends the front matter at the next line that starts with `---`, even when more follows on that line, such as the underline of a heading or the second row of a table. It then cuts that line in two. rasp ends the front matter only at a line that holds nothing but the delimiter, as Jekyll, Hugo and GitHub do. The one exception is [the section name of an Internet-Draft](markdown-draft-sections.md), such as `--- abstract`.

With the source:

```text
---

a | b
---|---
c | d
```

Prettier prints:

```text
---
a | b
---

|---
c | d
```

rasp prints:

```text
***

| a   | b   |
| --- | --- |
| c   | d   |
```
