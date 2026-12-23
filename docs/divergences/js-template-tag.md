# JavaScript: a template tag that is a statement stays on its line

A site generator such as Jekyll fills in `{{ content }}` in a script. JavaScript reads the tag as a block inside a block, and Prettier 3.10.3 writes it over five lines:

```text
{
  {
    content;
  }
}
```

The generator no longer finds the tag then. rasp leaves a block that starts with `{{` and ends with `}}` on one line as it is written when it holds one expression and no semicolon at its end.
