# SCSS: a map key with several parts stays on one line

When a key of an SCSS map has several parts and its value is a map or a list in parentheses, Prettier 3.10.3 breaks the line inside the key, however short it is. rasp breaks only the value.

With the source:

```text
$map: (
  "a" "b": (c: d)
);
```

Prettier prints:

```text
$map: (
  "a"
    "b": (
      c: d,
    )
);
```

rasp prints:

```scss
$map: (
  "a" "b": (
      c: d,
    )
);
```
