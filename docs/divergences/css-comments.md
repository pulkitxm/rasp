# CSS, SCSS and Less: a comment inside a statement stays where it was written

Prettier 3.10.3 deletes a comment between some tokens, moves a `;` or an `!important` into a `//` comment, or needs two or three runs until the result stops changing. rasp keeps every comment between the tokens it was written between, and a second run changes nothing. Where Prettier settles after more runs, rasp prints that result at once.

With the source:

```text
a {
  .m() // about m
    !important;
}
```

Prettier prints the following, where `!important;` is part of the comment:

```text
a {
  .m() // about m !important;
}
```

rasp prints:

```text
a {
  .m() // about m
  !important;
}
```

rasp also puts one space around a comment where Prettier copies the spaces of the source, for example before a `;`, after `!important`, inside a media query and next to an operator. A comment after a map or before a map's `:` does not move the map one level in:

```scss
$sizes: (
  small: 1px,
) /* in px */;
```

The files in `tests/fixtures/css-comment-positions` list the positions: a comment at `|` prints as in Prettier, one at `¦` prints as described here.
