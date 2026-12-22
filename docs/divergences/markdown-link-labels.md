# Markdown: the label of a link stays as written

A reference such as `[a\_b]` finds its definition by the label as it is written, with its backslashes. Prettier 3.10.3 removes the backslash from the definition but not from the text, and doubles a backslash that escapes nothing, so the link is gone from the page.

With the source:

```md
See [a\_b] and [c\d].

[a\_b]: /b
[c\d]: /d
```

Prettier prints:

```text
See [a\_b] and [c\d].

[a_b]: /b
[c\\d]: /d
```

rasp prints the source.
