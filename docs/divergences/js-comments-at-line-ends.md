# JavaScript and TypeScript: a comment that ends a line does not move in front of a token that needs its line

```ts
class Shop {
  static // from the API
  async load() {}
}

type Id = Shop[/*
 */
"id"];
```

Prettier 3.10.3 prints `static async // from the API` with `load() {}` on the next line, which is a property `async` and a method `load`. The same happens behind `static` with `override`, `readonly`, `accessor` and `abstract`. A comment behind `async *` or `async [` stays there, as in Prettier.

Prettier prints the comment of the type in front of the `[`. The code is then a type `Shop` and a separate array. In front of `extends` in a conditional type and `is` in a type predicate without `asserts`, the result does not parse.

The same happens to a multi-line comment in the brackets of an array type, as in `Shop[/* ... */][]`.

rasp leaves these comments where they are, also where Prettier's result would be valid.

A comment on its own line behind the last type of `(A | B)["id"]` stays in the parentheses. Prettier moves it into the brackets.
