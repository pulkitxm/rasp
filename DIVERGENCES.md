# Divergences

Places where `rasp fmt` deliberately prints something other than the formatter it otherwise matches, because matching it would change what the code does or renders.

## Markdown: MkDocs pages keep what their renderer reads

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
