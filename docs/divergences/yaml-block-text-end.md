# YAML: a block text that ends the file gains no line break

The value of a `|` or `>` block ends with a line break only when the file does. In a file that ends with

```text
token: |
  abc
```

and no line break after `abc`, the token is `abc`. Prettier 3.10.3 ends every file with a line break, which makes the token `abc` and a line break. rasp leaves the end of such a file as it is. Every other YAML file ends with a line break.
