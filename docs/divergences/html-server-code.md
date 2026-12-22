# HTML: pages with server code stay as written

Mako runs the lines that start with `%` and the code in `<%! %>`, and ERB, EJS and ASP run the code in `<% %>`. Prettier 3.10.3 reads both as text, joins the lines and removes repeated spaces, also inside strings. A `% endif` that shares its line with other text, or Python code on one line, does not run any more. rasp leaves an HTML page or an HTML code block in Markdown with such code as it is. Comments and scripts with a template type, such as `text/template`, do not count.

With the source:

```html
<ul>
% for item in items:
% if item.shown:
<li>${item.name}</li>
% endif
% endfor
</ul>
```

Prettier prints the following, and rasp prints the source:

```html
<ul>
  % for item in items: % if item.shown:
  <li>${item.name}</li>
  % endif % endfor
</ul>
```
