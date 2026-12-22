# YAML: an escaped space at the end of a line stays

In a double-quoted text, `\ ` at the end of a line is a space that belongs to the value. Prettier 3.10.3 removes the space and leaves the backslash, which then joins the two lines, so the value changes.

With the following source, whose value is `one  two` (`␠` stands for a space):

```text
a: "one\␠
  two"
```

Prettier prints the following, whose value is `onetwo`:

```text
a: "one\
  two"
```

rasp prints the source. This is also true for an escaped tab, and with `proseWrap` set to `always` no line ends at an escaped space.
