# Markdown: a long rule on the first line is no front matter

Front matter opens with exactly three dashes. Prettier 3.10.3 also takes a first line of four or more dashes for its start. The end is then the first three dashes of the next such line, and the rest of that line becomes a list item without text.

With the source:

```text
----

text

----

more
```

Prettier prints:

```text
----

text

---

-

more
```

rasp prints:

```text
***

text

---

more
```
