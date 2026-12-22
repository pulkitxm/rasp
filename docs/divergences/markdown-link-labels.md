# Markdown: a link label keeps its escapes

A reference and its definition belong together when their labels are written the same way, escapes included. Prettier 3.10.3 removes the escapes it does not need from the label of a definition and of `[text][label]`, but not from `[label]`, so the link is lost.

With the source:

```text
[a\_b]

[a\_b]: https://example.com
```

Prettier prints `[a_b]: https://example.com`, and the page shows `[a_b]` instead of a link. rasp prints the label as written.
