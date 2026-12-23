# TypeScript: two line comments around a `;` stay two comments

```text
type Id = string // from the API
; // eslint-disable-line
```

Prettier 3.10.3 joins them for type aliases and the members of interfaces, so the second one no longer works: `type Id = string; // from the API // eslint-disable-line`. rasp starts a new line for the second one, as Prettier does after other statements:

```ts
type Id = string; // from the API
// eslint-disable-line
```
