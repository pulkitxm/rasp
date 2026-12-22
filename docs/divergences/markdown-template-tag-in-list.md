# Markdown: content of a list item below a template tag stays there

Jekyll, Hugo and Go templates replace a line such as `{% if a %}` before anything reads the Markdown, so an indented block below the tag still belongs to the list item above it. Prettier 3.10.3 ends the list at the tag and moves the block to the first column, which takes it out of the item. rasp prints such a list as written, with its tags. When a tag is the last line of a list item and text follows directly below it, Prettier puts a blank line between them, which takes the text out of the item. rasp adds none.

With the source:

```text
- a
{% if b %}
  - c
{% endif %}
```

Prettier prints the following, rasp keeps the source:

```text
- a
{% if b %}
- c
{% endif %}
```
