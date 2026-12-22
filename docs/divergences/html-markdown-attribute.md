# HTML: Markdown inside an element stays as written

Python-Markdown (`md_in_html`), kramdown and PHP Markdown Extra read the content of an element with the attribute `markdown` as Markdown. Prettier 3.10.3 formats that content as HTML text and joins its lines, also in the HTML code blocks of a Markdown page, so an example of a list no longer holds a list.

With the source:

```html
<div class="grid cards" markdown>

- one
- two

</div>
```

Prettier prints the following, which renders one paragraph:

```text
<div class="grid cards" markdown>- one - two</div>
```

rasp prints the source. This holds for `markdown` without a value and with the values `1`, `block`, `span` and `true`, in HTML files and in HTML code blocks.
