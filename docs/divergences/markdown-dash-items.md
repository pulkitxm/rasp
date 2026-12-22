# Markdown: a list item that holds only dashes stays a list item

Prettier 3.10.3 writes every list with `-` as its marker. An item whose text is `--` then becomes `- --`, which is a horizontal rule, and the list is cut in two:

```text
* one
* --
* two
```

rasp uses `*` for such a list, so nothing changes in the example. A list with an item `**` gets `-`.
