# CSS: a comma at the end of a value stays where it has a meaning

Prettier 3.10.3 removes a comma at the end of a value. rasp keeps it where the result differs without it:

- A custom property can hold the first part of a list, comma included. Without the comma, the values that `var()` joins are no longer a list.
- In SCSS, `$list: a,` is a list of one item, and `append()` joins the next item with a comma only then.
- In a CSS or Less property, the browser rejects a declaration such as `font-family: Inter,` as a whole. Without the comma it would start to apply.

In an SCSS property, in an SCSS variable with two or more items and in a Less variable the comma changes nothing, so rasp removes it too.

With the source:

```scss
$fonts: "Inter",;

a {
  --shadow: 0 0 1px red,;
  box-shadow: var(--shadow) 0 0 2px blue;
}
```

Prettier prints:

```scss
$fonts: "Inter";

a {
  --shadow: 0 0 1px red;
  box-shadow: var(--shadow) 0 0 2px blue;
}
```

rasp prints the source.
