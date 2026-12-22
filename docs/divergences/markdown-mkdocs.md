# Markdown: MkDocs pages keep what their renderer reads

MkDocs renders pages with Python-Markdown, where an indent of four spaces decides what belongs to an admonition, a collapsible block, a content tab or a list item. Prettier 3.10.3 reads the same text as CommonMark and removes or shortens that indent, so the page renders differently.

With the source `docs/page.md`, next to a `mkdocs.yml`:

```text
!!! warning "Careful"
    - one
    - two

- a
    - b
```

Prettier prints the following, which renders one paragraph without a box and one flat list:

```text
!!! warning "Careful" - one - two

- a
  - b
```

rasp prints the source.

- A `!!!`, `???`, `???+`, `=== "Tab"` or `///` line with an indented block under it stays as written, with its block, in every Markdown file. Inside a list item the whole block moves with the item.
- In the pages of a MkDocs site, the files under `docs_dir` of the nearest `mkdocs.yml`, content inside a list item is indented by at least four spaces, and a list that follows a line of text directly gets no blank line before it. Everywhere else lists look as Prettier prints them.

Checked with Python-Markdown 3.11.4 and pymdown-extensions 14.0.1.
