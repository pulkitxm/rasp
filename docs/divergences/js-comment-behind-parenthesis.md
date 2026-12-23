# JavaScript: a line comment behind the `(` of a named function stays there

```text
function sum( // both must be numbers
  first, second) {
  return first + second;
}
```

Prettier 3.10.3 moves the comment behind the `{`, and a second run moves it into the body:

```js
function sum(first, second) {
  // both must be numbers
  return first + second;
}
```

rasp leaves it with the parameters:

```js
function sum( // both must be numbers
  first,
  second,
) {
  return first + second;
}
```
