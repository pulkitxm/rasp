# Markdown: attribute lines of kramdown and Python-Markdown stay next to their block

Jekyll, GitHub Pages and MkDocs give a block an id, a class or a table of contents with a line such as `{:toc}` or `{: .wide}` directly above or below it. Prettier 3.10.3 reads that line as text: it moves it into the list item, quote or table above it, and away from the heading it belongs to. The page then loses its table of contents, classes and ids. rasp keeps such a line as written, on its own line.

With the source:

```text
* TOC
{:toc}

## Install *it*
{: #install}

| a | b |
|---|---|
| 1 | 2 |
{: .wide}
```

Prettier prints:

```text
- TOC
  {:toc}

## Install _it_

{: #install}

| a         | b   |
| --------- | --- |
| 1         | 2   |
| {: .wide} |
```

rasp prints:

```text
- TOC
{:toc}

## Install _it_
{: #install}

| a   | b   |
| --- | --- |
| 1   | 2   |
{: .wide}
```
