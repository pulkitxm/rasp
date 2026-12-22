# Markdown: front matter without a closing line stays as written

A Markdown file can hold nothing but front matter, and the line that should close it is sometimes missing. gray-matter 4.0.3, which Eleventy, Gatsby and Docusaurus use, then reads the whole file as front matter. Prettier 3.10.3 formats it as Markdown and the data is lost.

With the source:

```text
---
name: One
options:
  - first
  - second
```

Prettier prints:

```text
***

name: One
options:

- first
- second
```

rasp prints the source. It does so when the first line after `---` is a key with a colon and every other line is a key, a list item, a comment, indented or blank.
