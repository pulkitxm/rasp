# HTML: Django and Jinja tags stay as written

Prettier 3.10.3 reads `{% if %}`, `{{ value }}` and `{# note #}` in an HTML file as text, attributes or script code. It breaks tags over several lines, which Django does not accept, joins the spaces inside them, splits one tag into several attributes and changes the quotes around them. rasp writes every tag back exactly as it was and lays out the page around it.

With the source:

```html
<option value="{{ choice.value }}" {% if choice.value == field.data %}selected{% endif %}>{{ choice.label|default('a  b') }}</option>
<script>
const data = JSON.parse('{{ data|tojson }}');
</script>
```

Prettier prints the following, where the `if` tag is gone, the default has one space less and the script ends its string at the first quote of the JSON text:

```html
<option
  value="{{ choice.value }}"
  {%
  if
  choice.value=""
  ="field.data"
  %}selected{%
  endif
  %}
>
  {{ choice.label|default('a b') }}
</option>
<script>
  const data = JSON.parse("{{ data|tojson }}");
</script>
```

rasp prints:

```html
<option
  value="{{ choice.value }}"
  {% if choice.value == field.data %}selected{% endif %}
>
  {{ choice.label|default('a  b') }}
</option>
<script>
  const data = JSON.parse('{{ data|tojson }}');
</script>
```

A `style` attribute that contains a tag stays as written, and so does a page whose tags cannot be kept, such as one with an unquoted attribute value that contains a tag.

An HTML code block in a Markdown file stays as written when formatting it would change a tag.
