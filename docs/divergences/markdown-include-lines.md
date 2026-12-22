# Markdown: a code block with an include line stays as written

MkDocs with the snippets extension replaces a line such as `--8<-- "docs/a.html"` in a code block with the text of that file. The line has to stay on its own, but Prettier 3.10.3 formats the block as HTML, and `--8<-- "docs/a.py"` is valid Python too. rasp leaves a block with such a line as it is.

With the source:

````text
```html
--8<-- "docs/a.html"
--8<-- "docs/b.html"
```
````

Prettier prints the following, which includes neither file:

````text
```html
--8<-- "docs/a.html" --8<-- "docs/b.html"
```
````

rasp prints the source as it is.
