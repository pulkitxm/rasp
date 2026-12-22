# HTML: expressions of a Fluid template stay as written

TYPO3 templates are HTML files with `<f:if>` elements and expressions such as `{f:translate(key: 'title')}`. Prettier 3.10.3 refuses a page with an expression between the attributes of an element, reads an expression in a `style` attribute as CSS and breaks others over several lines. rasp writes every expression back exactly as it was and lays out the page around it. It does so for files named `*.fluid.html` and for HTML files that use the `f:` namespace. In a `<script>`, a pair of braces with only a name or a call of a namespace in it counts as an expression.

With the source:

```html
<f:section name="Main">
<input name="{name}"{f:if(condition: value, then: ' checked="checked"')} />
<iframe src="{url}" style="{f:if(condition: '{mode} == \'slider\'', then: 'height: 0px;')}"></iframe>
</f:section>
```

Prettier refuses the page because of the second line. rasp prints:

```html
<f:section name="Main">
  <input name="{name}" {f:if(condition: value, then: ' checked="checked"')} />
  <iframe
    src="{url}"
    style="{f:if(condition: '{mode} == \'slider\'', then: 'height: 0px;')}"
  ></iframe>
</f:section>
```
