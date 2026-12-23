# CSS, SCSS and Less: a slash has the same space on both sides

Prettier 3.10.3 keeps, adds or removes the space on one side of a `/` only, depending on the kinds of the two values. Some of these results change again on the next run: `.5/$a` becomes `0.5/$a` first and `0.5 / $a` after that. rasp prints a `/` with one space on both sides or with none, and prints the final form at once.

With the source:

```text
a {
  margin: $a/ 2;
  padding: #{$a}/2;
  width: 2/#{$a};
  font: 12px/ 1.5 b;
}
```

Prettier prints:

```text
a {
  margin: $a/ 2;
  padding: #{$a}/ 2;
  width: 2 /#{$a};
  font: 12px/1.5 b;
}
```

rasp prints:

```scss
a {
  margin: $a / 2;
  padding: #{$a}/2;
  width: 2/#{$a};
  font: 12px / 1.5 b;
}
```
