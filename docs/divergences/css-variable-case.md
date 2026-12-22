# CSS: a variable of another language keeps its capitals

Some projects keep Less or PostCSS code in `.css` files, where `@name: value` sets a variable. Prettier 3.10.3 writes the names of at-rules in small letters. It leaves a variable alone when a space, a quote or a `#` follows the colon, but not when a word follows it directly or a space comes before the colon. The uses of the variable keep their capitals, so they no longer find it.

With the source:

```css
@mainColor:red;
a {
  color: @mainColor;
}
```

Prettier prints:

```css
@maincolor:red;
a {
  color: @mainColor;
}
```

rasp prints the source. Real at-rules such as `@Media` still get small letters.
