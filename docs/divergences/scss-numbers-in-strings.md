# SCSS: a number in a string inside `#{}` keeps its digits

When a string holds an interpolation that repeats the string's own quotes, Prettier 3.10.3 takes the inner string for bare code and rewrites a number in it. In Sass the inner text is a string, so its value changes.

With the source:

```scss
a {
  b: "size-#{f(".50")}";
}
```

Prettier prints:

```scss
a {
  b: "size-#{f("0.5")}";
}
```

rasp prints the source.
