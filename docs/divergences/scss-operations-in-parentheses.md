# SCSS: an operation in parentheses is no list

When the value of a map key or of a named argument is an operation in parentheses, or has parentheses inside an operation, Prettier 3.10.3 prints the parentheses like a list: one item per line, with a comma at the end. In Sass `(a + b,)` is a list and `(a + b)` is a number. rasp keeps the operation on one line and adds no comma.

With the source:

```text
$map: (
  "a": (b + c)
);
```

Prettier prints:

```text
$map: (
  "a": (
    b + c,
  ),
);
```

rasp prints:

```scss
$map: (
  "a": (b + c),
);
```
