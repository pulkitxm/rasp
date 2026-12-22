# YAML: indented front matter stays as written

Prettier 3.10.3 removes the indent of the first line of the front matter, but not of the lines below it. A list whose items are indented then changes: the second item becomes part of the first one. rasp keeps front matter of several lines as written when its first line is indented.

With the source:

```text
---
 - first
 - second
---
```

Prettier prints the following, which is a list with the single item `first - second`:

```text
---
- first
  - second
---
```

rasp prints the source.
