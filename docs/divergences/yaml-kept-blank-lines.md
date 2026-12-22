# YAML: a text in front matter keeps its number of blank lines

In YAML, the lines after `|+` or `>+` keep every blank line below them as part of the value. When such a text is the last entry of the front matter, or of a YAML block in a Vue file, Prettier 3.10.3 always prints exactly one blank line after it. A text without a blank line gains one, and a text with several loses all but one, so the value changes. rasp prints as many blank lines as the source has.

With the source:

```text
---
text: |+
  a
---
```

Prettier prints:

```text
---
text: |+
  a

---
```

rasp prints the source as it is.
