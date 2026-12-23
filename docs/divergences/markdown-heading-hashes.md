# Markdown: a heading keeps the `#` in its text

Only the last run of `#` in a heading is its closing sequence. Everything before it is text. Prettier 3.10.3 prints that text without a closing sequence of its own, so the next reader takes the `#` in the text for one and drops it. rasp prints a closing `#` when the text ends in a `#` after a space, in Markdown and in MDX.

The source, a heading with the text `C #`:

```text
# C # #
```

Prettier prints the following, a heading with the text `C`. rasp keeps the source:

```text
# C #
```
