# Markdown: a tag line directly below a list item or a quote continues its text

Prettier 3.10.3 reads a line that holds only a tag as an HTML block when it follows the text of a list item or a quote. CommonMark does not let such a line end a paragraph, so with Hugo and markdown-it it is part of the text. GitHub ends the list or the quote there. rasp reads the line as text, so the lines after it stay in the item, and keeps a tag that starts left of the text of its item at the column of the outer list or quote it reaches, so that both show the page as before.

With the source:

```text
- a
<br>
b
```

Prettier prints the following, which moves `b` out of the list:

```text
- a
<br>

b
```

rasp keeps the source.
