# Markdown: an HTML block below a list stays outside of it

Prettier 3.10.3 prints every list item with a short marker, `- a`, but keeps the spaces in front of an HTML block. A block that stood below a list because its indent was too small for `-   a` is then deep enough for the new marker, so it moves into the list item and its later lines leave it again. rasp leaves one space in front of the block, which is never deep enough for an item. A comment keeps its spaces, as in Prettier.

With the source:

```text
-   a

  <p>
 b
</p>
```

Prettier prints the following, which renders the paragraph inside the list item:

```text
- a

  <p>
 b
</p>
```

rasp prints:

```text
- a

 <p>
 b
</p>
```
