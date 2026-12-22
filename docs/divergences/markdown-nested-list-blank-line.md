# Markdown: a nested list keeps the blank line above it

A numbered list that starts with another number than 1 needs a blank line above it, or it is text. Inside a list item, Prettier 3.10.3 removes the blank line between a template tag, a formula or a link definition and the list below it.

With the source:

```md
- a

  {% endraw %}

  4. b
```

Prettier prints the following, where the number is part of a paragraph:

```text
- a

  {% endraw %}
  4. b
```

rasp prints the source.
