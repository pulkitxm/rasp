# JavaScript and TypeScript: an ignored expression that needs its parentheses keeps the comment inside them

```js
if (
  (a  ,  b // prettier-ignore
  )
)
  c();

(new   Shop // prettier-ignore
)(1);
```

Prettier 3.10.3 prints the comment behind the `)` in the first statement. In the second one it leaves out the parentheses, so `Shop` takes the `(1)` as its own arguments. rasp keeps the parentheses with the comment inside, so that the next run still finds the ignored code.
