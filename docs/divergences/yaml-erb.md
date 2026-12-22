# YAML: a file that only ERB makes valid stays as written

Rails reads `config/database.yml`, `config/storage.yml` and test fixtures through ERB first, so they may hold whole lines of Ruby, or Ruby values such as `<%= { a: 1 }.to_json %>`. Such a file is only YAML after ERB ran, and Prettier 3.10.3 stops with a syntax error. When a YAML file does not parse and has a `<% %>` tag, rasp leaves the file as it is, names it in a warning with the reason, and does not count it as an error. A tag in a comment does not matter: a broken file whose only tags stand in comments is an error, as any other YAML file.

With the source:

```text
production:
<% if ENV["DATABASE_URL"] %>
  url:   <%= ENV["DATABASE_URL"] %>
<% else %>
  database:   app
<% end %>
```

Prettier prints:

```text
[error] SyntaxError: Implicit keys need to be on a single line (2:1)
```

rasp prints `warning: config/database.yml was left unformatted: it is no YAML before its <% %> tags run: Syntax error: ...` and keeps:

```text
production:
<% if ENV["DATABASE_URL"] %>
  url:   <%= ENV["DATABASE_URL"] %>
<% else %>
  database:   app
<% end %>
```
