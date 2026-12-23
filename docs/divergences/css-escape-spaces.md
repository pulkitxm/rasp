# CSS, SCSS and Less: two spaces after an escape stay

The first space after a hex escape belongs to the escape, and only the second one separates two values. Prettier 3.10.3 prints one space, which joins the two values into one word. rasp keeps both.

With the source:

```css
a {
  b: a\31  b;
}
```

Prettier prints:

```text
a {
  b: a\31 b;
}
```

rasp keeps the source as it is.
