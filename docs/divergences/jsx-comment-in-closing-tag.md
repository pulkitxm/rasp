# JSX: a comment at the end of a nested closing tag stays in the tag

```jsx
page = (
  <Card>
    <Title>Offers</Title // from the shop
    >
  </Card>
);
```

Prettier 3.10.3 moves the comment behind the tag, where it is text that the page shows:

```text
page = (
  <Card>
    <Title>Offers</Title> // from the shop
  </Card>
);
```

The same happens to a block comment on its own line. rasp leaves both in the tag.
