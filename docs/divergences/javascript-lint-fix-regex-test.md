# JavaScript: `lint --fix` keeps a regex test on a value that may not be a string

oxlint 1.98.0 rewrites `/^touch/.test(event.type)` (`unicorn/prefer-string-starts-ends-with`). The regex returns `false` for `undefined`, `null` and numbers, and `startsWith` throws an error for them:

```js
/^touch/.test(event.type);

// oxlint --fix
event.type.startsWith("touch");
```

rasp reports the finding and leaves the code as it is, unless the value is a string or a template literal. The ESLint plugin does not fix such a value on its own either.
