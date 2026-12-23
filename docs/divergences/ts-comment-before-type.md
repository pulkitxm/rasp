# TypeScript: a line comment before the `=` of a type alias gets its own line

```text
type Id // from the API
  = Brand<string>;
```

Prettier 3.10.3 needs two runs. The first one prints `type Id = // from the API` with the type below it, and the second one moves the comment to a line of its own. rasp prints that at once:

```ts
type Id =
  // from the API
  Brand<string>;
```
