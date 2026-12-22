# HTML: `white-space` and `display` in a `style` attribute count

Whether white space in a page can be seen depends on the styles of an element. Prettier 3.10.3 uses the browser defaults for each tag and does not read the `style` attribute. It writes this address on one line, and the line breaks disappear from the page:

```html
<p style="white-space: pre-line">
  1 High Street
  Springfield
</p>
```

In HTML files, rasp keeps the content of an element as written when its `style` attribute sets `white-space` to `pre`, `pre-wrap`, `pre-line` or `break-spaces`. When it sets `display` to `inline`, `inline-block`, `inline-flex`, `inline-grid` or `inline-table`, rasp adds no space around an element such as `<div>`, because that space would be visible. Vue, Angular and Astro remove or join such white space when they compile a template, so nothing changes there. Styles from a class or a style sheet are not known, as in Prettier.
