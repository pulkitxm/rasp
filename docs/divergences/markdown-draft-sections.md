# Markdown: the section name of an Internet-Draft stays on its line

Drafts of internet standards are often written in Markdown for kramdown-rfc. Their front matter has no closing line of its own: it ends where the line `--- abstract` starts the first section. Prettier 3.10.3 takes the dashes for the end of the front matter and prints the name of the section as a code block, so the draft no longer builds.

With the source:

```text
---
title: A

--- abstract

Text.
```

Prettier prints:

````text
---
title: A
---

```
abstract
```

Text.
````

rasp keeps `--- abstract` as it is.
