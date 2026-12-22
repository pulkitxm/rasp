# Markdown: a hard line break beside a template tag stays

Two spaces at the end of a line are a line break on the page. Prettier 3.10.3 reads a line that starts with a `{{ }}` or `{% %}` tag as a block of its own and drops the spaces after it and before it. Jekyll and Hugo fill in the tag before or while they read the Markdown, so the break is lost on their pages. rasp keeps it.

With the source, where the first two lines end with two spaces:

```text
{{ page.author }}
{{ page.date }}
Berlin
```

Prettier prints the lines without the spaces. rasp prints them as they are.
