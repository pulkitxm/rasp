# Divergences

Places where `rasp fmt` deliberately prints something other than the formatter it otherwise matches, because matching it would change what the code does or renders. The few entries that are only about layout say so.

## YAML: indented front matter stays as written

Prettier 3.10.3 removes the indent of the first line of the front matter, but not of the lines below it. A list whose items are indented then changes: the second item becomes part of the first one. rasp keeps front matter of several lines as written when its first line is indented.

With the source:

```text
---
 - first
 - second
---
```

Prettier prints the following, which is a list with the single item `first - second`:

```text
---
- first
  - second
---
```

rasp prints the source.

## Markdown: front matter without a closing line stays as written

A Markdown file can hold nothing but front matter, and the line that should close it is sometimes missing. gray-matter 4.0.3, which Eleventy, Gatsby and Docusaurus use, then reads the whole file as front matter. Prettier 3.10.3 formats it as Markdown and the data is lost.

With the source:

```text
---
name: One
options:
  - first
  - second
```

Prettier prints:

```text
***

name: One
options:

- first
- second
```

rasp prints the source. It does so when the first line after `---` is a key with a colon and every other line is a key, a list item, a comment, indented or blank.

## YAML: template values in double braces stay together

Go templates, Jinja and Helm write a value as `{{ name }}`. Without quotes, YAML reads that as a mapping inside a mapping, and Prettier 3.10.3 prints a space between the braces. The file is no template any more then. rasp prints a value that is wrapped in `{{` and `}}` as written.

With the source:

```text
replicas:   {{ .Values.replicas }}
```

Prettier prints:

```text
replicas: { { .Values.replicas } }
```

rasp prints:

```text
replicas: {{ .Values.replicas }}
```

## YAML: an escaped space at the end of a line stays

In a double-quoted text, `\ ` at the end of a line is a space that belongs to the value. Prettier 3.10.3 removes the space and leaves the backslash, which then joins the two lines, so the value changes.

With the following source, whose value is `one  two` (`␠` stands for a space):

```text
a: "one\␠
  two"
```

Prettier prints the following, whose value is `onetwo`:

```text
a: "one\
  two"
```

rasp prints the source. This is also true for an escaped tab, and with `proseWrap` set to `always` no line ends at an escaped space.

## YAML: a comment below a block text in a list stays a comment

```text
script:
  - |
      make test
    # make lint
  - make build
```

Prettier 3.10.3 gives the comment the indentation of the text, and `# make lint` becomes a line of the script. rasp puts the comment below the dash of its item:

```yaml
script:
  - |
    make test
  # make lint
  - make build
```

## YAML: a text in front matter keeps its number of blank lines

In YAML, the lines after `|+` or `>+` keep every blank line below them as part of the value. When such a text is the last entry of the front matter, or of a YAML block in a Vue file, Prettier 3.10.3 always prints exactly one blank line after it. A text without a blank line gains one, and a text with several loses all but one, so the value changes. rasp prints as many blank lines as the source has.

With the source:

```text
---
text: |+
  a
---
```

Prettier prints:

```text
---
text: |+
  a

---
```

rasp prints the source as it is.

## YAML: a block text that ends the file gains no line break

The value of a `|` or `>` block ends with a line break only when the file does. In a file that ends with

```text
token: |
  abc
```

and no line break after `abc`, the token is `abc`. Prettier 3.10.3 ends every file with a line break, which makes the token `abc` and a line break. rasp leaves the end of such a file as it is. Every other YAML file ends with a line break.

## Helm: chart templates are left alone

Files in the `templates` folder of a chart, next to its `Chart.yaml`, are Go templates that become YAML when Helm renders them. Prettier 3.10.3 formats the ones that happen to parse as YAML and reports the others as syntax errors. Its changes reach the rendered chart. With the source:

```text
password: '{{ .Values.password }}'
text: |
        {{ .Values.text | nindent 8 }}
```

Prettier prints:

```text
password: "{{ .Values.password }}"
text: |
  {{ .Values.text | nindent 8 }}
```

YAML reads a backslash in the first password as it is, and in the second as the start of an escape sequence. rasp formats `Chart.yaml` and the values files and leaves the templates as written. This holds for every file in that folder, whatever its extension, except Python files.

## YAML: a file that only ERB makes valid stays as written

Rails reads `config/database.yml`, `config/storage.yml` and test fixtures through ERB first, so they may hold whole lines of Ruby, or Ruby values such as `<%= { a: 1 }.to_json %>`. Such a file is only YAML after ERB ran, and Prettier 3.10.3 stops with a syntax error. When a YAML file does not parse, rasp takes out the ERB tags: a line that holds only tags goes, a `<%= %>` beside other text becomes a plain value, and every other tag goes. When the rest parses, rasp leaves the file as it is. When it does not parse either, rasp reports the error. A file that does parse also stays as written when formatting would change the Ruby inside a tag, or move or indent a line that holds only ERB tags or the line that opens a longer one, or indent a line whose tag writes line breaks of its own, such as `- <%= hosts.join("\n  - ") %>`, or when it has a line of `<% %>` statements and formatting would change anything, because that can change what ERB makes of the file. Prettier moves such a tag onto the line of the key above it. Prettier also turns `'<%= password %>'` into `"<%= password %>"`, where a backslash in the password starts an escape sequence; rasp keeps the quotes around a `<%= %>`. `rasp fmt` names every YAML file that it leaves for ERB, and `rasp fmt --check` reports it as not checked and fails; list it in `.prettierignore` to skip it.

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

rasp prints:

```text
production:
<% if ENV["DATABASE_URL"] %>
  url:   <%= ENV["DATABASE_URL"] %>
<% else %>
  database:   app
<% end %>
```

## Swift: the line after a shebang stays on its own line

swift-format 6.4.4 moves a comment that follows a `#!` line onto the `#!` line, and another one on every further run. The script then no longer starts, because the comment becomes part of the interpreter's name or arguments. It also misses a `// swift-format-ignore-file` there. rasp formats the code below the shebang on its own and puts the shebang back as written, with one blank line after it where the source had any.

With the source:

```text
#!/usr/bin/env swift
// Prints a greeting.
print( "hi" )
```

swift-format prints:

```text
#!/usr/bin/env swift  // Prints a greeting.
print("hi")
```

rasp prints:

```text
#!/usr/bin/env swift
// Prints a greeting.
print("hi")
```

## CSS: a variable of another language keeps its capitals

Some projects keep Less or PostCSS code in `.css` files, where `@name: value` sets a variable. Prettier 3.10.3 writes the names of at-rules in small letters. It leaves a variable alone when a space, a quote or a `#` follows the colon, but not when a word follows it directly or a space comes before the colon. The uses of the variable keep their capitals, so they no longer find it.

With the source:

```css
@mainColor:red;
a {
  color: @mainColor;
}
```

Prettier prints:

```css
@maincolor:red;
a {
  color: @mainColor;
}
```

rasp prints the source. Real at-rules such as `@Media` still get small letters.

## Markdown: MkDocs pages keep what their renderer reads

MkDocs and Zensical render pages with Python-Markdown, where an indent of four spaces decides what belongs to an admonition, a collapsible block, a content tab or a list item. Prettier 3.10.3 reads the same text as CommonMark and removes or shortens that indent, so the page renders differently.

With the source `docs/page.md`, next to a `mkdocs.yml`:

```text
!!! warning "Careful"
    - one
    - two

- a
    - b
```

Prettier prints the following, which renders one paragraph without a box and one flat list:

```text
!!! warning "Careful" - one - two

- a
  - b
```

rasp prints the source.

- A `!!!`, `???`, `???+`, `=== "Tab"` or `///` line with an indented block under it stays as written, with its block, in every Markdown file. Inside a list item the whole block moves with the item.
- When such a block starts on the line right below a list item or a quote, outside of its indent, it gets a blank line before it. Prettier reads that line as more text of the item and moves the block into it.
- In the pages of such a site, the files under `docs_dir` of the nearest `mkdocs.yml` or `zensical.toml`, content inside a list item is indented by at least four spaces, and a list that follows a line of text directly gets no blank line before it. A page without such a config is treated the same when one of the blocks above is indented by four spaces or more inside a list item. Everywhere else lists look as Prettier prints them. A site in several languages can have one file for each, such as `mkdocs.de.yml` or `zensical.fr.yml`.

Checked with Python-Markdown 3.11.4 and pymdown-extensions 14.0.1.

## Markdown: a template tag over several lines stays as written

A shortcode or tag that opens on one line and closes on a later one (`{{< … >}}`, `{{% … %}}`, `{% … %}` or `{{ … }}`) stays as written. Inside a list item it moves with its item; there, a `{% … %}` or `{{ … }}` with a line that starts with a list marker is formatted as in Prettier. Prettier 3.10.3 reads its lines as Markdown: it removes their indent, and takes a line that starts with `>}}` for a quote, which breaks the tag.

With the source:

```text
{{< figure
    src="a.png"
>}}
```

rasp changes nothing. Prettier prints:

```text
{{< figure
src="a.png"

> }}
```

A tag that never closes, or a `{{` or `{%` with an empty line before its end, is text like any other. A backquote or `~` inside a tag also makes it text.

## Markdown: indented text below a template tag stays indented

In documentation built with Liquid, Jekyll or a similar template language, a line such as `{% data steps.open_settings %}` stands for list items that are inserted when the page is built. A paragraph, picture, code block or list below it that is indented by two or three spaces then belongs to the last of these items. Prettier 3.10.3 does not know that, removes the indent, and the page shows the text outside the list, which also restarts the numbers.

With the source:

```text
1. Open the page.
{% data steps.open_settings %}

   ![The settings](settings.png)

1. Select **Save**.
```

Prettier prints:

```text
1. Open the page.
{% data steps.open_settings %}

![The settings](settings.png)

1. Select **Save**.
```

rasp prints the source.

This holds at the top level of a file, for every block below a line that is only a `{% %}` or `{{ }}` tag without an indent, up to the next heading. Indented text in other places loses its indent as in Prettier.

## Astro: text inside a component keeps its edge whitespace

prettier-plugin-astro 1.1.2 lays out a component's direct text like element text: it drops whitespace at the edges and joins lines. Astro passes that text to the component's slot as written, so the plugin's layout changes the rendered page. rasp keeps a line break wherever the source has whitespace at an edge, and keeps text glued to a tag glued.

With a component `I` that renders `<em><slot /></em>`, and the source:

```text
<p>Read the<I>
  docs
</I>today.</p>
```

which renders `<p>Read the<em>\n  docs\n</em>today.</p>` and reads "Read the docs today.":

prettier-plugin-astro prints the following, which renders `<p>Read the<em>docs</em>today.</p>` and reads "Read thedocstoday.":

```text
<p>
  Read the<I>docs</I>today.
</p>
```

rasp prints the following, which renders `<p>Read the<em>\n    docs\n  </em>today.</p>` and still reads "Read the docs today.":

```text
<p>
  Read the
  <I>
    docs
  </I>
  today.
</p>
```

Checked with `astro build` on Astro 7.4.14.

## JavaScript: `lint --fix` keeps a regex test on a value that may not be a string

oxlint 1.98.0 rewrites `/^touch/.test(event.type)` (`unicorn/prefer-string-starts-ends-with`). The regex returns `false` for `undefined`, `null` and numbers, and `startsWith` throws an error for them:

```js
/^touch/.test(event.type);

// oxlint --fix
event.type.startsWith("touch");
```

rasp reports the finding and leaves the code as it is, unless the value is a string or a template literal. The ESLint plugin does not fix such a value on its own either.

## JavaScript: a template tag that is a statement stays on its line

A site generator such as Jekyll fills in `{{ content }}` in a script. JavaScript reads the tag as a block inside a block, and Prettier 3.10.3 writes it over five lines:

```text
{
  {
    content;
  }
}
```

The generator no longer finds the tag then. rasp leaves a block that starts with `{{` and ends with `}}` on one line as it is written when it holds one expression and no semicolon at its end.

## PHP: the project's oldest PHP version decides the syntax

mago 1.66.3 formats for the newest PHP version unless a mago config names another one. In a project that supports PHP 8.1, as this `composer.json` says, it writes code that PHP 8.1 refuses:

```json
{ "require": { "php": "^8.1" } }
```

```php
// input
$a = (new Foo())->bar();

// mago fmt
$a = new Foo()->bar();

// rasp fmt
$a = (new Foo())->bar();
```

The same goes for the comma after the last parameter of a function, which PHP 7.4 refuses.

When the project has no mago config, rasp gives mago the oldest version that `require.php` in the nearest `composer.json` allows, and PHP 7.4 when nothing names a version. `rasp lint` passes the version of `composer.json` too, so it does not ask for functions that PHP version does not have. With a mago config or `MAGO_PHP_VERSION`, rasp prints what mago prints.

## HTML: pages with FreeMarker or Velocity code stay as written

FreeMarker and Velocity are the template languages of many Java projects, often in files that end in `.html`. Prettier 3.10.3 reads their code as text, joins the lines and removes repeated spaces, also inside strings. In Velocity, `##` starts a comment that ends with the line, so a directive that moves behind it does not run any more. Prettier rejects most pages with FreeMarker blocks. rasp leaves an HTML page or an HTML code block in Markdown with such code as it is, and names a page it leaves in a warning. A directive counts at the start of a line. Elsewhere it counts when its argument starts with a `$`, or with a quote and no letter stands before the `#`, or when the page also holds a `##` or an `#end`. It does not count inside a comment, unless that is a conditional comment, inside `{{ }}`, or in the text of `<pre>`, `<textarea>` and any `<script>` that is not `text/html`.

With the source:

```html
<div>
#set($a = 1) ## first
#set($b = 2)
<p>$b</p>
</div>
```

Prettier prints the following, where `$b` has no value, and rasp prints the source:

```html
<div>
  #set($a = 1) ## first #set($b = 2)
  <p>$b</p>
</div>
```

## Kotlin: the semicolon of an empty `else` is not dropped

ktlint 2.0.0 removes the semicolon that ends an `else` without a body. The next statement then becomes that body. rasp leaves such a file as written and reports that it could not be formatted.

With the source:

```text
fun close(done: Boolean) {
    if (done) save() else;
    exit()
}
```

ktlint prints the following, which only calls `exit` when `done` is false:

```text
fun close(done: Boolean) {
    if (done) save() else
    exit()
}
```

## EditorConfig: a comment can follow a section header

Prettier 3.10.3 ignores a whole `.editorconfig` when a comment follows a section header, as in `[*.md] # docs`. rasp reads the section and leaves out the comment.

## SQL: a comment after a long statement stays behind it

When a line with a comment at its end is longer than `max_line_length`, sqruff 0.44.0 moves the comment above the line. After a finished statement that puts the comment in front of the statement it follows. Migrations of drizzle are split at the comment `--> statement-breakpoint`, so statements that ran one by one then run together.

With the source:

```sql
CREATE UNIQUE INDEX groups_external_id ON groups (external_id);--> statement-breakpoint
CREATE UNIQUE INDEX users_external_id ON users (external_id);
```

sqruff prints:

```sql
--> statement-breakpoint
CREATE UNIQUE INDEX groups_external_id ON groups (external_id);
CREATE UNIQUE INDEX users_external_id ON users (external_id);
```

rasp leaves such a comment where it is, in `rasp fmt` and in `rasp lint --fix`. The long line is still reported as `LT05`. Comments inside a statement stay as well, see "SQL: comments and hints stay where they are".

## A bracketed query after WITH does not stop LT08

sqruff 0.44.0 crashes in LT08 when the query after `WITH` is in brackets and
nothing follows it:

```sql
WITH a AS (SELECT 1 AS x)

(SELECT x FROM a)
```

rasp gives the rule only the opening bracket of that query, so the tables are
still checked and the file is linted and formatted. Without the blank line,
`rasp fmt` adds it.

## LT06 leaves Oracle functions alone

In the Oracle dialect sqruff 0.44.0 gives function names a kind of their own,
and LT06 crashes on every call, such as `SELECT MAX(a) FROM t`. rasp skips LT06
for a call the rule cannot read, so the other rules still run.

## SQL: a file is formatted statement by statement

sqruff parses a whole file at once, skips a file larger than 20,000 bytes and
gives up on one of a few hundred kilobytes. `rasp fmt` cuts a file at each `;`
that ends its line, so it also formats a dump of several megabytes. It still
formats a file as a whole, and a very large one not at all, when the file has

- a `noqa` comment, a setting inside it or a templater,
- both Windows and Unix line endings,
- a backslash, if the dialect is ANSI, Athena or Redshift, or
- a config that sets `maximum_empty_lines_between_statements` or
  `maximum_empty_lines_between_batches` to 0, or
  `minimum_empty_lines_between_statements` above 0.

The result is that of the whole file, except that a statement does not suffer
from another one:

- After some statements, such as `SELECT * FROM t UNPIVOT (a FOR b IN (c));` in
  Spark SQL, sqruff indents all statements that follow. rasp does not.
- When sqruff cannot read back what one fix of a rule made, it drops all fixes
  of that rule in the file. rasp drops those of that statement.
- sqruff leaves the blanks at the end of some files. rasp removes them.

## SQL text that a space would change keeps its spacing

LT01 of sqruff 0.44.0 puts spaces around and between operator characters even
where they are part of a name or a value, takes a word apart from a quote or a
number next to it, and removes spaces where that makes another operator or
another word:

```sql
SET path = s3a://bucket/path-to/data;
CREATE USER 'a'@'localhost' IDENTIFIED BY 'b';
SELECT 'abc' ^@ 'a';
SELECT ~ ~5;
SELECT x'00ff' FROM t;
SELECT a MULTISET EXCEPT b FROM t;
DELIMITER ;
```

sqruff writes `s3a: / / bucket / path - to / data`, `'a' @ 'localhost'`,
`^ @'a'`, `~~5`, `x '00ff'`, `MULTISETEXCEPT` and `DELIMITER;`, which is another
setting, an account name some servers refuse, a syntax error, another operator,
a column with an alias, an unknown word and a command without its argument.
rasp neither reports nor fixes a space where the fix would join two words, take
a word apart from the number or the quote it belongs to, take the `:` off a
parameter such as `:name`, or change such an `@` or two operator characters. The same goes for everything inside the `SET`
statements of Spark, Databricks, Hive and Impala, the script bodies of Exasol
and the operator names of Postgres, as in `OPERATOR(public.<%)`.

## SQL: a fix that would change the code is not written

sqruff 0.44.0 writes the result of its fixes without comparing it with the
source, and some fixes lose code. With `rules = all` it turns

```sql
SELECT -- first
    a
FROM t;
```

into a query without its column:

```sql
SELECT -- first a
FROM t;
```

rasp keeps such a column on its own line. It also reads every SQL file before
and after a fix with a reader of its own. It follows each fix that adds, removes
or changes code from rule to rule, and expects exactly that change at exactly
that place. When a word, a string, an operator or a comment is lost, added,
moved or changed anywhere else, the file stays as it was, rasp names it with the
line, and the run ends with exit code 2. `rasp fmt --check` also ends with exit
code 2 for a file that could not be parsed or checked. sqruff also turns
all line breaks of a file with Windows line endings into `\n`, those inside
strings too; rasp changes only the parts that a rule fixed.

## SQL: comments and hints stay where they are

sqruff 0.44.0 moves a comment at the end of a line that is too long above that
line, and `DISTINCT` in front of a comment that follows `SELECT`. In BigQuery
this can put `#legacySQL` in front of a query, where it chooses another
language. rasp leaves the comment behind its word, so `LT05` and `LT10` still
report the line. Only a comma or an operator may move past a comment, as `LT03`
and `LT04` do. A hint such as `/*+ BROADCAST(t) */` keeps every byte, also in
Spark and Databricks, where sqruff changes its spaces and its case.

## SQL: a fix that can change the result of a query is only reported

With `ST06` on, sqruff 0.44.0 sorts simple columns before calculations, also
where the place of a column decides its meaning:

```sql
INSERT INTO x (p, q) SELECT b + 1, a FROM t;
```

sqruff writes this, which swaps `p` and `q`:

```sql
INSERT INTO x (p, q) SELECT a, b + 1 FROM t;
```

`rasp lint --fix` reports the finding and leaves the code. It applies the fixes
of the layout and capitalisation rules and of `AL01`, `AL02`, `AL05`, `AL09`,
`AM02`, `AM03`, `AM05`, `CV01`, `CV02`, `CV03`, `CV04`, `CV06`, `CV07`, `CV10`,
`CV11`, `ST01`, `ST08`, `ST09`, `ST12`, `TQ03` and `TQ04`. All other rules only
report. For the rules it does apply, it leaves out the fixes that are not safe:

- `AL01` and `AL02` never remove an `AS`, and `AL02` adds none before a string,
  which some dialects join with the string before it, nor after a word such as
  `BINARY`, which sqruff reads as a column.
- A word such as `FINAL` or `SEMI` after a table is no alias, so `AL01`, `AL05`
  and `AM05` leave it alone. This matters most without a `dialect`.
- `AM02` adds `DISTINCT` to `UNION` only where the dialect knows it, and `AM05`
  changes no join in ClickHouse, where `SEMI INNER JOIN` is an error.
- `AL05` keeps every alias in ClickHouse and in a file with hints. Elsewhere it
  keeps an alias that is used in another place of the statement, the alias of a
  subquery, a function or a column list, and the alias of a table whose name
  stands in another place of the statement.
- `AL09`, `AL05` and `CP02` keep the names of a T-SQL query with `FOR JSON` or
  `FOR XML`. `AL09` works only in dialects that fold the case of names, since
  the others name the result after the table without the alias.
- `CP02` changes names only in dialects that fold their case, and never a name
  with letters outside ASCII or the JSON path of an Oracle column. Without a
  `dialect` rasp cannot know whether case counts, so `CP02` and `AL09` only
  report then. The same goes for Redshift, since rasp cannot see whether
  `enable_case_sensitive_identifier` is on, and for Trino and Athena, which name
  a column of the result as the query spells it.
- In BigQuery sqruff reads a word such as `day` in the brackets of any call as a
  part of a date, so the column in `f(a, day)` becomes `DAY`. Where the dialect
  does not fold case and the function takes no such part, `CP01` does not report
  the name, and `CP03` and `CP05` report it without changing it.
- `CP05` changes only types that rasp knows, and `CP03` in BigQuery only its own
  functions. In ClickHouse they change nothing. `CP03` also leaves the name in a
  statement such as `DROP FUNCTION myAvg` and the table functions of T-SQL,
  since both name a function of the user.
- `ST08` keeps the brackets of a row and of a subquery.
- `ST01` keeps the `ELSE NULL` of a PL/SQL `CASE` statement, which raises an
  error without it, and that of a `CASE` with a comment. `AL05` keeps an alias
  that follows a `--` comment.
- `AL09` and `ST08` only report in a file with a templater, where
  `:user_id AS user_id` names the column of a value.
- `CV02` changes functions only in queries, and keeps `NVL` in Oracle.
- `CV07` removes brackets only around a query that is a whole statement, and
  keeps those of `SET VAR (a, b) = (SELECT 1, 2)` in Spark SQL.
- `CV06` and `ST12` leave MySQL files with a `DELIMITER` command alone.
- `CV10` changes quotes only in BigQuery, Hive and Impala, and keeps those of
  `ADD FILE` and `ADD JAR`. Elsewhere double quotes mean a name, or a setting can
  make them mean one, such as `ANSI_QUOTES` in MySQL and
  `spark.sql.ansi.doubleQuotedIdentifiers` in Spark.
- A fix that would change the value of a string, or whose text holds a comment, is
  never applied. So `CV07` only reports the brackets of `(/* c */ SELECT 1)`.
- `CV11` changes nothing in ClickHouse, writes `::` only where the dialect has it,
  and does not rewrite a cast that is followed by `[`, `.` or `:`, nor from or to
  `CONVERT`, nor `a::timestamp AT TIME ZONE 'UTC'` and `a::interval day`.
- `ST09` keeps the sides of `&<` and `&>`.
- `CV01` leaves an operator alone that touches the next one, as in `b<>-1`, since
  Postgres reads `!=-` as one operator. `CV11` leaves `-1::text` alone, which
  casts before it negates.
- No rule may change, split or join an operator. The only exceptions are the
  swaps of `CV01` and `ST09`, the `*` of `CV04` and the `::` of `CV11`.

`rasp lint --fix` also repeats the fixes until they change nothing more, so a
second run finds nothing left to do. sqruff 0.44.0 needs two runs for some
files with `rules = all`.

## SQL: an odd statement or option does not end the run

Some rules of sqruff 0.44.0 panic, for example `ST08` on

```sql
SELECT DISTINCT
( a) FROM t;
```

rasp hands `CP05`, `LT05`, `LT08`, `LT10` and `ST08` the statement without the
blanks or comments they cannot handle. It does not ask a rule about code that
the rule cannot read: `CV05` about an operator without a right side, `CV10`
about a string that is not closed, `ST02` and `ST04` about a `CASE` without a
whole `WHEN`, `LT03` and `LT04` about an operator or a comma that starts the file.
`U&'a' UESCAPE x` counts as a statement that cannot be parsed. An option with a
value on which sqruff panics, such as `aliasing = foo`, is an error that names
the option.

## SQL: a line with noqa stays one line

`-- noqa` covers one line. When sqruff 0.44.0 splits such a line, the comment
stays behind its last part, and the next run changes the parts it no longer
covers. rasp neither splits a line with a `noqa` comment nor joins it with
another one, and no layout rule moves code off it. `rasp lint` still reports the
layout, and the other lines are laid out as usual.

rasp also leaves out a fix that would change a line on which `noqa`, or a range
from `noqa: disable=` to `noqa: enable=`, turns the rule off. sqruff looks only
at the line of the finding, so it splits the lines of a protected list when the
`SELECT` stands in front of the range.

## SQL: the lines after a missing line break keep their indentation

For a list that starts on the line of its keyword, such as `SELECT a,` with `b,`
and `c` on the next lines, LT02 asks for a line break before `a`. sqruff 0.44.0
then also reports the correctly indented `c` as "Line should not be indented",
because it forgets the missing break after one line. sqlfluff does not report
it. rasp judges all other lines as if the missing line break were there.

With `indented_joins = True` and `indented_on_contents = False`, sqruff can ask
for a line break without finding a place for it, and it ends the whole run. rasp
leaves out that one line break and reports the other findings.

## SQL: LT09 adds no empty line before FROM

When the only column moves up to `SELECT`, sqruff 0.44.0 leaves an empty line
before `FROM` in the dialects `sparksql` and `databricks`, and in some
statements of other dialects. rasp leaves none.

## ClickHouse engines and types keep their case

ClickHouse reads the names of engines and types letter by letter, but CP01 of
sqruff 0.44.0 treats some of them as keywords. It turns `ENGINE = MySQL(...)`
into `ENGINE = MYSQL(...)` and `Tuple(Int8, Int8)` into `TUPLE(Int8, Int8)`,
which ClickHouse does not know. rasp leaves these names alone.

## LT07 reports every closing bracket

When several tables of one `WITH` clause close on the line of their last
column, sqruff reports one of them, and which one changes from run to run:

```sql
WITH a AS (
    SELECT 1 AS x),

b AS (
    SELECT 2 AS x)

SELECT x FROM a
```

rasp reports all of them, here on lines 2 and 5. `rasp fmt` and
`rasp lint --fix` correct all of them, as sqruff does.

## Ruby: `lint --fix` leaves out corrections that change the program

Some corrections that RuboCop 1.93.0 calls safe delete code or change what it does. rasp reports these findings and leaves the code as written.

The specification below loses its assertion, and the settings file for Compass, which reads the local variables, loses its settings:

```ruby
result.should == 2
css_dir = "public/stylesheets"

# rubocop --autocorrect
result.should
"public/stylesheets"
```

- rasp applies no correction of a cop with `AutoCorrect: contextual`, such as `Lint/Void`, `Lint/UselessAssignment` or `Lint/UselessAccessModifier`. RuboCop itself holds these back in editors. The last one removes a whole line, and so empties the file `class A; private; X = 1; end`.
- `Style/EvalWithLocation` replaces the file name and the line that the code passes to `eval`. `Style/FormatString` turns `'%s %s' % %w[a b]` into a call with the variables `a` and `b`. `Lint/RedundantSplatExpansion` turns `1, *[2, 3]` into `1, [2, 3]`. `Style/ParallelAssignment` assigns the whole list to `a` in `(a,), b = [1, 2], 3`. rasp applies none of these.
- `Style/NilComparison` and `Style/NonNilCheck` turn `result.should == nil` into `result.should.nil?`, which checks nothing. rasp keeps a comparison after `should`, `should_not` and `be`.
- `Style/RedundantRegexpEscape` turns `/[^#\{b}]/` into `/[^#{b}]/`, where `#{` starts an interpolation. rasp keeps that backslash.
- When the corrections of a run would turn a file with valid syntax into one with a syntax error, rasp applies only those that keep the syntax valid.

## HTML: elements that end an svg keep their spaces

```text
<svg><b> a </b></svg>
<svg><pre>  a  b </pre></svg>
```

A browser ends an `<svg>` at a `<b>`, a `<pre>`, a `<p>` or another of the HTML elements the standard lists, so they and what follows them are normal page content and their spaces show. Prettier 3.10.3 treats them as drawings and prints `<b>a</b>` and `<pre>a b</pre>`. rasp keeps the spaces, also in Astro files, where prettier-plugin-astro 1.1.2 drops those of the `<b>`.

## HTML: dashes that would become front matter are refused

```text
---<div></div>---<html>
```

Here the dashes are text. Prettier 3.10.3 puts each `---` on a line of its own, and its next run reads the lines between them as front matter. rasp names the file and leaves it as it is.

## HTML: a script whose end tag is cut short is refused

```html
<script></script</script>
```

To a browser the first `</script` is a part of the script, since no space, `/` or `>` follows it. Prettier 3.10.3 starts a new line behind it, and then it ends the script. rasp names the file and leaves it as it is.

## HTML: an end tag of an iframe inside a tag that would change is refused

```text
<iframe><p id=a title="</iframe>"></p></iframe>
```

A browser ends the iframe at the first `</iframe`, also in the value of an attribute, so `<p id=a title="` is its text. Prettier 3.10.3 reads the content of an iframe as markup, and adds quotes to that text. rasp names the tag and leaves the file as it is when the text would change. When only spaces and line breaks differ, it formats the page.

## HTML: the ends of a conditional comment stay in one piece

Outlook and old versions of Internet Explorer read the text between `<!--[if gte mso 9]>` and `<![endif]-->`. When no space stands next to these marks, Prettier 3.10.3 breaks the lines inside them, so `<!` and `[endif]-->` land on two lines and Outlook does not find the end. rasp breaks the line on the inner side of the mark, or not at all when the comment holds an unfinished tag. Browsers read the whole text as a comment, so nothing changes for them.

With the source:

```text
<!--[if gte mso 9]><style>li { text-indent: -1em; }</style><![endif]-->
```

Prettier prints:

```text
<!--[if gte mso 9
  ]><style>
    li {
      text-indent: -1em;
    }
  </style><!
[endif]-->
```

rasp prints:

```text
<!--[if gte mso 9]>
  <style>
    li {
      text-indent: -1em;
    }
  </style>
<![endif]-->
```

## Astro: a line break next to a comment in text stays, and a space there stays a space

Whether Astro renders a line break next to a comment in text depends on the version and on `compressHTML`: Astro 7 drops it, while Astro 3 to 6, and `compressHTML: true` or `false` in any version, show it as a space. A line break that is added, removed or turned into a space there changes the page for some projects. rasp keeps a line break where the source has one, and keeps a space on its line, so the page stays the same in every version. The same goes for the whitespace before the first `<` of a text that opens no tag, as in `a <= b`.

With the source:

```text
<p>
  Sold out<!-- TODO -->
  since yesterday
</p>
<p>aaaaaaaaaaaaaaaaaaaaaaaa bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb Row<!-- comment --> more text</p>
```

prettier-plugin-astro 1.1.2 prints:

```text
<p>
  Sold out<!-- TODO -->
  since yesterday
</p>
<p>
  aaaaaaaaaaaaaaaaaaaaaaaa bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb Row<!-- comment -->{" "}
  more text
</p>
```

rasp prints:

```text
<p>
  Sold out<!-- TODO -->
  since yesterday
</p>
<p>
  aaaaaaaaaaaaaaaaaaaaaaaa bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb
  Row<!-- comment --> more text
</p>
```

With a space on both sides of the comment, rasp may break the line after the comment, as the other space still shows.

## Astro: the last text of a page keeps the gap before it

```astro
<b>x</b>
.
```

Astro 7 drops a line break between a tag and a text, but not before the last text at the top level of a page: there it shows as a space. prettier-plugin-astro 1.1.2 prints `<b>x</b>.` and the space is gone. It also starts a new line between a long `<b>…</b>` and a long word that touches it, which adds a space. rasp keeps the line break of the first and prints the second on one line, even if that line is too long.

## Astro: a line break beside a single character stays

```astro
<a href="/">Home</a>
|
<a href="/about">About</a>
```

prettier-plugin-astro 1.1.2 prints `<a href="/">Home</a>|<a href="/about">About</a>`, as Prettier does in JSX for a text of one character. Astro 7 shows the two alike, but Astro 3 to 6, and `compressHTML: true` or `false` in any version, show a space for each line break, and the words then touch. rasp keeps the line breaks, as it does beside a longer text.

## Astro: markup in parentheses keeps them before other code

```text
{(<b>x</b>) || fallback}
{(<b>y</b>) /* note */}
```

When markup comes first in the braces, Astro 7 reads everything behind it as text. prettier-plugin-astro 1.1.2 removes the parentheses, and the page then shows `x || fallback` and `y /* note */`. rasp keeps the parentheses. It removes them where nothing follows, as in `{(<b>x</b>)}`.

## Astro: a comment or a loose `<` that a new layout would change is refused

```text
{
  <!-- note -->
  <{" "}y
}
```

Astro 7 drops the `y` behind the written space, and reads the text `< y` once the space is a plain one. A comment before the name of a tag, as in `</* a   b */meta>`, is read as text by the formatter, which would join its spaces. prettier-plugin-astro 1.1.2 makes a start tag of that one, `< /* a b */ meta />`. When a page holds such a `<`, rasp reads its own output again, and compares the tags, texts and comments with the source. Only when one of them differs does it name the place and leave the file as it is. A `<` in a text, as in `<p>1 < 2</p>`, stays a text and is formatted.

## Astro: a written space in the last text of a page stays written

```text
<b>x</b>
y{" "}z
```

Astro 7 keeps the line break before the last text at the top level of a page. prettier-plugin-astro 1.1.2 prints `<b>x</b>y z`, which joins the two words. rasp keeps the line break and the `{" "}`.

## Astro: markup in the front matter leaves it as written

```text
---
const note = <p   >hi</p>;
---
```

prettier-plugin-astro 1.1.2 formats this front matter as JSX. In Astro it is TypeScript, where `<p>` before a value is a type, and Astro 7 reports an error. rasp leaves the front matter as it is and formats the page below it.

## Astro: front matter that does not end is refused

```text
note{" "}---
<p>---</p>
```

Astro 7 reads no front matter here, because the `{` comes before the first `---`. prettier-plugin-astro 1.1.2 prints `note ---`, and Astro then takes everything from there to the next `---` as front matter. rasp reads its own output again, and when it holds front matter that the source does not, it names the place and leaves the file as it is.

## Astro: the project decides which line breaks are spaces

Astro 7 drops a line break between two tags. Astro 3 to 6, and `compressHTML: true` or `false` in any version, show it as a space. prettier-plugin-astro 1.1.2 assumes Astro 7 unless `astroCompressHTML` is set, so in an Astro 6 project it puts a space between two tags that touch. When the option is not set, rasp reads `compressHTML` from the nearest `astro.config`, else takes the default of the `astro` version in `package.json` or in the pnpm or Bun catalog it names.

With `"astro": "^6.0.0"` and the source:

```text
<p>(<b>aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa</b><b>bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb</b>)</p>
```

prettier-plugin-astro prints a line break, which Astro 6 shows as a space:

```text
<p>
  (<b>aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa</b>
  <b>bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb</b>)
</p>
```

rasp prints what the plugin prints with `astroCompressHTML: "html"`:

```text
<p>
  (<b>aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa</b
  ><b>bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb</b>)
</p>
```

## HTML and Markdown: front matter with a line that starts with dashes stays as written

```text
---
a:   1
--- note
b: 2
---
```

Only a line that holds nothing but `---` ends the front matter of a page. Prettier 3.10.3 ends it at `--- note` and prints the rest as text of the page. rasp keeps the whole block as it is, because formatting the YAML could make a closing line of one inside it. The same holds for Markdown.

## JavaScript: a template whose HTML ends inside `<pre>` stays as written

```text
/* HTML */ `<pre> `;
```

Prettier 3.10.3 adds `</pre>` and a space behind it. In a `pre` or a `textarea` that the template leaves open, every space counts. rasp leaves the template as it is.

## HTML: Django and Jinja tags stay as written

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

## HTML: `white-space` and `display` in a `style` attribute count

Whether white space in a page can be seen depends on the styles of an element. Prettier 3.10.3 uses the browser defaults for each tag and does not read the `style` attribute. It writes this address on one line, and the line breaks disappear from the page:

```html
<p style="white-space: pre-line">
  1 High Street
  Springfield
</p>
```

In HTML files, rasp keeps the content of an element as written when its `style` attribute sets `white-space` to `pre`, `pre-wrap`, `pre-line` or `break-spaces`. When it sets `display` to `inline`, `inline-block`, `inline-flex`, `inline-grid` or `inline-table`, rasp adds no space around an element such as `<div>`, because that space would be visible. Vue, Angular and Astro remove or join such white space when they compile a template, so nothing changes there. Styles from a class or a style sheet are not known, as in Prettier.

## HTML: pages with server code stay as written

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

## HTML: pages of October CMS and Winter CMS stay as written

A page, layout, partial or mail template of these systems is a `.htm` file with settings in the INI format, then PHP code and then the markup, with a line of `==` between the parts. Prettier 3.10.3 reads the settings as text and joins their lines, so the page loses its address and its layout. rasp leaves an HTML file as it is when it does not start with `<` and has a line with only `==`.

With the source:

```html
title = "Blog post"
url = "/blog/:slug"
==
<h1>{{ post.title }}</h1>
```

Prettier prints the following, and rasp prints the source:

```html
title = "Blog post" url = "/blog/:slug" ==
<h1>{{ post.title }}</h1>
```

## Markdown: a code span line that would open a block stays indented

Prettier 3.10.3 prints the later lines of a code span without the indentation of the list or quote around it, so each run moves such a line further to the left. Once it is far enough left, a line that starts like a list item, a heading or another block is no longer part of the code span. rasp keeps the indentation of those lines and moves the others where repeated runs of Prettier put them.

With the source:

```text
- a `b(
      - c)` d
```

which renders one item, Prettier prints the following on its second run, which renders a list inside the item:

```text
- a `b(
  - c)` d
```

rasp prints the source as it is.

## SCSS: a number in a string inside `#{}` keeps its digits

When a string holds an interpolation that repeats the string's own quotes, Prettier 3.10.3 takes the inner string for bare code and rewrites a number in it. In Sass the inner text is a string, so its value changes.

With the source:

```scss
a {
  b: "size-#{f(".50")}";
}
```

Prettier prints:

```scss
a {
  b: "size-#{f("0.5")}";
}
```

rasp prints the source.

## SCSS: a list in parentheses in a map gets no comma

In Sass, `(1px 2px)` is a list of two lengths and `(1px 2px,)` is a list with one item that holds two lengths. Prettier 3.10.3 breaks such a value of a map and adds the comma, so `nth($value, 1)` returns something else. rasp keeps the value on its line and adds no comma. It does the same for a sum or a condition such as `($x + 1)` and for a value with a sign such as `(-$x)`.

With the source:

```scss
$sizes: (
  "small": (1px 2px),
);
```

Prettier prints the following, and rasp prints the source:

```scss
$sizes: (
  "small": (
    1px 2px,
  ),
);
```

## SCSS: a comment in a media query with an interpolation is kept

Prettier 3.10.3 removes a comment from the list of an `@media` rule that holds `#{}`. rasp keeps it.

With the source:

```scss
@media screen and #{$wide}, /* note */ #{$tall} {
  a {
    b: c;
  }
}
```

Prettier prints `@media screen and #{$wide},  #{$tall} {`, and rasp prints the source.

## Markdown: a pipe in a link of a table cell stays escaped

A `|` inside a table cell needs a backslash, also in the address or the title of a link. Prettier 3.10.3 drops that backslash, so the next reader of the file ends the cell in the middle of the link.

With the source:

```md
| Type                            | Required |
| ------------------------------- | -------- |
| [a\|b](/types/a\|b.html "c\|d") | yes      |
```

Prettier prints the following, where the link is gone and the row has four cells:

```text
| Type                          | Required |
| ----------------------------- | -------- |
| [a\|b](/types/a|b.html "c|d") | yes      |
```

rasp prints:

```md
| Type                            | Required |
| ------------------------------- | -------- |
| [a\|b](/types/a\|b.html "c\|d") | yes      |
```

## CSS: a comma at the end of a value stays where it has a meaning

Prettier 3.10.3 removes a comma at the end of a value. rasp keeps it where the result differs without it:

- A custom property can hold the first part of a list, comma included. Without the comma, the values that `var()` joins are no longer a list.
- In SCSS, `$list: a,` is a list of one item, and `append()` joins the next item with a comma only then.
- In a CSS or Less property, the browser rejects a declaration such as `font-family: Inter,` as a whole. Without the comma it would start to apply.

In an SCSS property, in an SCSS variable with two or more items and in a Less variable the comma changes nothing, so rasp removes it too.

With the source:

```scss
$fonts: "Inter",;

a {
  --shadow: 0 0 1px red,;
  box-shadow: var(--shadow) 0 0 2px blue;
}
```

Prettier prints:

```scss
$fonts: "Inter";

a {
  --shadow: 0 0 1px red;
  box-shadow: var(--shadow) 0 0 2px blue;
}
```

rasp prints the source.

## SCSS: a number divided by a variable is printed in its final form

Prettier 3.10.3 needs two runs for `.5/$a`: the first prints `0.5/$a` and the next `0.5 / $a`. rasp prints `0.5 / $a` at once.

With the source:

```text
a {
  margin: .5/$a;
}
```

Prettier prints:

```text
a {
  margin: 0.5/$a;
}
```

rasp prints:

```scss
a {
  margin: 0.5 / $a;
}
```

## SCSS: a map key with several parts stays on one line

When a key of an SCSS map has several parts and its value is a map or a list in parentheses, Prettier 3.10.3 breaks the line inside the key, however short it is. rasp breaks only the value.

With the source:

```text
$map: (
  "a" "b": (c: d)
);
```

Prettier prints:

```text
$map: (
  "a"
    "b": (
      c: d,
    )
);
```

rasp prints:

```scss
$map: (
  "a" "b": (
      c: d,
    )
);
```

## CSS, SCSS and Less: two spaces after an escape stay

The first space after a hex escape belongs to the escape, and only the second one separates two values. Prettier 3.10.3 prints one space, which joins the two values into one word. rasp keeps both.

With the source:

```css
a {
  b: a\31  b;
}
```

Prettier prints:

```text
a {
  b: a\31 b;
}
```

rasp keeps the source as it is.

## SCSS: an operation in parentheses is no list

When the value of a map key or of a named argument is an operation in parentheses, or has parentheses inside an operation, Prettier 3.10.3 prints the parentheses like a list: one item per line, with a comma at the end. In Sass `(a + b,)` is a list and `(a + b)` is a number. rasp keeps the operation on one line and adds no comma.

With the source:

```text
$map: (
  "a": (b + c)
);
```

Prettier prints:

```text
$map: (
  "a": (
    b + c,
  ),
);
```

rasp prints:

```scss
$map: (
  "a": (b + c),
);
```

## Markdown: a tag line directly below a list item or a quote continues its text

Prettier 3.10.3 reads a line that holds only a tag as an HTML block when it follows the text of a list item or a quote. CommonMark does not let such a line end a paragraph, so with Hugo and markdown-it it is part of the text. GitHub ends the list or the quote there. rasp reads the line as text, so the lines after it stay in the item, and keeps a tag that starts left of the text of its item at the column of the outer list or quote it reaches, so that both show the page as before.

With the source:

```text
- a
<br>
b
```

Prettier prints the following, which moves `b` out of the list:

```text
- a
<br>

b
```

rasp keeps the source.

## Markdown: a code block with an include line stays as written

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

## Markdown: code between highlight tags stays as written

Jekyll shows the text between `{% highlight ruby %}` and `{% endhighlight %}` as code, and Hugo does the same with `{{< highlight go >}}`. Prettier 3.10.3 reads the lines between the tags as text: it removes their indentation and joins some of them. rasp keeps everything between the tags `highlight`, `codeblock`, `code` and `mermaid` and formats the text around them.

With the source:

```text
{% highlight python %}
def run():
    if ready:
        # start here
        start()
{% endhighlight %}
```

Prettier prints the following, which does not run as Python any more:

```text
{% highlight python %}
def run():
if ready: # start here
start()
{% endhighlight %}
```

rasp keeps the source.

## Markdown: the blocks inside a definition stay there

Hugo, Jekyll, PHP Markdown Extra and Pandoc read `: text` below a term as its definition, and indented blocks below it as a part of it. Prettier 3.10.3 does not know definitions. It moves those blocks to the first column, which takes them out of the definition. rasp prints a definition with indented blocks below it as written.

## Markdown: front matter ends only at a line of its own

A page can start with a `---` line that is a rule, not front matter. Prettier 3.10.3 ends the front matter at the next line that starts with `---`, even when more follows on that line, such as the underline of a heading or the second row of a table. It then cuts that line in two. rasp ends the front matter only at a line that holds nothing but the delimiter, as Jekyll, Hugo and GitHub do.

With the source:

```text
term
: def

  second paragraph
```

Prettier prints the following, rasp keeps the source:

```text
term
: def

second paragraph

---

a | b
---|---
c | d
```

Prettier prints:

```text
---
a | b
---

|---
c | d
```

rasp prints:

```text
***

| a   | b   |
| --- | --- |
| c   | d   |
```

## `.inc`, `.scd`, `.syntax`, `.yy` and `.ice` files are left alone

Prettier 3.10.3 picks a parser from the file extension and reads `.inc` as HTML, `.scd` as Markdown, `.syntax` as YAML, and `.yy` and `.ice` as JSON. In most projects these extensions belong to other languages: `.inc` is a C, assembly, BitBake or PHP include, `.scd` a scdoc manual page, `.syntax` a Midnight Commander highlighting file, `.yy` a Bison grammar and `.ice` a Slice interface.

Prettier turns this C include:

```text
// Opcodes.
#ifndef OP
#define OP(name)
#endif
OP(ADD)
```

into this, where the first comment has swallowed `#ifndef OP`:

```text
// Opcodes. #ifndef OP #define OP(name) #endif OP(ADD)
```

rasp formats none of these files.

## Spelling: encrypted files are left alone

typos 1.53.0 checks every text file, also `config/credentials.yml.enc` of a Rails app. The encrypted text can hold letters that look like a typo, and a corrected letter makes the file unreadable for good. For example, `typos --write-changes` puts an `a` in front of the letters `n` and `d` when they stand alone between two signs, because it reads them as the word `and`.

`rasp spell` and `rasp check` do not read files that end in `.enc`, `.encrypted`, `.gpg`, `.pgp` or `.age`.

## GCC machine descriptions named `.md` are left alone

GCC keeps the description of each processor in `.md` files, which Prettier 3.10.3 reads as Markdown. It turns this:

```text
;; Registers from r0 to r15.
(define_predicate "low_register_operand"
  (and (match_code "reg")
       (match_test "REGNO (op) <= 15")))
```

into this:

```text
;; Registers from r0 to r15.
(define_predicate "low_register_operand"
(and (match_code "reg")
(match_test "REGNO (op) <= 15")))
```

rasp leaves a `.md` file alone when it starts with `;`, `/*` or `(define_` and has a line that starts with `(define_`.

## Notebooks: integers keep every digit

ruff 0.17.7 writes a notebook again from numbers of 64 bits, so an integer in a saved output or in the metadata that does not fit is rounded. rasp puts the digits back.

With the source:

```json
{ "id": 123456789012345678901234567890 }
```

ruff prints `{ "id": 1.2345678901234568e29 }`, rasp prints the source as it is.

## Markdown: a math block without an end gets none

Prettier 3.10.3 reads a line with only `$$` as the start of a math block that runs to the end of its quote, its list item or the file, and writes a second `$$` there. On GitHub, and wherever `$$` has no meaning, the new line is text on the page. rasp adds no `$$`. When the block is cut off because its next lines lack the `>` or the indent, rasp prints the quote or list and the text directly below it as written.

With the source:

```text
> $$
a
$$
```

Prettier prints the following, rasp keeps the source:

```text
> $$
> $$

a

$$

$$
```

## Markdown: an HTML block below a list stays outside of it

Prettier 3.10.3 prints every list item with a short marker, `- a`, but keeps the spaces in front of an HTML block. A block that stood below a list because its indent was too small for `-   a` is then deep enough for the new marker, so it moves into the list item and its later lines leave it again. rasp leaves one space in front of the block, which is never deep enough for an item. A comment keeps its spaces, as in Prettier.

With the source:

```text
-   a

  <p>
 b
</p>
```

Prettier prints the following, which renders the paragraph inside the list item:

```text
- a

  <p>
 b
</p>
```

rasp prints:

```text
- a

 <p>
 b
</p>
```

## CSS, SCSS and Less: a comment inside a statement stays where it was written

Prettier 3.10.3 deletes a comment between some tokens, moves a `;` or an `!important` into a `//` comment, or needs two or three runs until the result stops changing. rasp keeps every comment between the tokens it was written between, and a second run changes nothing. Where Prettier settles after more runs, rasp prints that result at once.

With the source:

```text
a {
  .m() // about m
    !important;
}
```

Prettier prints the following, where `!important;` is part of the comment:

```text
a {
  .m() // about m !important;
}
```

rasp prints:

```text
a {
  .m() // about m
  !important;
}
```

rasp also puts one space around a comment where Prettier copies the spaces of the source, for example before a `;`, after `!important`, inside a media query and next to an operator. A comment after a map or before a map's `:` does not move the map one level in:

```scss
$sizes: (
  small: 1px,
) /* in px */;
```

The files in `tests/fixtures/css-comment-positions` list the positions: a comment at `|` prints as in Prettier, one at `¦` prints as described here.

## PHP: an empty file stays empty

mago 1.66.3 writes a line break into an empty PHP file. PHP sends everything outside of `<?php` to the browser, so including such a file starts the page, and a later `header()` or `session_start()` fails with "headers already sent". rasp leaves an empty file as it is.

## Python: no dependency findings when the dependencies are dynamic

`dynamic = ["dependencies"]` leaves the list to the build backend, for example
to a Hatch plugin or to `setup.py`. deptry 0.25.1 then sees a project with no
dependencies and reports every import as missing. rasp reads the files that
`[tool.setuptools.dynamic]` names, and in the other cases it prints a warning
and leaves the dependency checks out. Test: `tests/deadcode_deptry.rs`.

deptry also skips notebook cells whose `source` is one string instead of a list
of lines. rasp reads both forms.

## Markdown: a pipe after two backslashes stays in its cell

GitHub and markdown-it read a `|` after any backslash as part of the cell. Prettier counts the backslashes, so it splits the cell at `\\|` and puts spaces there. On GitHub the text then moves to the next column and the last cell of the row is cut off.

With the source:

```text
| x        | y |
| -------- | - |
| `a\\|b` | c |
```

Prettier 3.10.3 prints:

```text
| x    | y   |
| ---- | --- |
| `a\\ | b`  | c   |
```

rasp prints:

```text
| x        | y   |
| -------- | --- |
| `a\\|b` | c   |
```

## PHP: `lint --fix` leaves out fixes that can change the program

mago 1.66.3 calls some fixes safe that change what a program does. rasp reports these findings, and `lint --fix` leaves the code as it is:

| Rule                                                           | What the fix does                                                                                                                                    |
| -------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------- |
| `inline-variable-return`                                       | removes the assignment in `$cache = load(); return $cache;`, also when `$cache` is static, global or a reference, so the value is lost               |
| `prefer-static-closure`                                        | adds `static` to closures that are bound to an object later, such as Laravel macros, or that call `self::method()`, and PHP then stops with an error |
| `lowercase-keyword`                                            | writes the constant `SELF`, which every CodeIgniter 3 project defines, as `self`                                                                     |
| `no-short-opening-tag`                                         | writes `<?if` as `<?phpif`                                                                                                                           |
| `no-redundant-string-concat`                                   | writes `"$" . "name"` as `"$name"`, a variable                                                                                                       |
| `no-empty-comment`                                             | writes `return/**/1` as `return1`                                                                                                                    |
| `no-redundant-yield-from`                                      | changes the keys of `yield from [1]; yield from [2];`                                                                                                |
| `constant-condition`                                           | removes `if (false) { yield 1; }`, which makes the function a generator                                                                              |
| `prefer-early-continue`                                        | turns `if ($a < $b)` into `if ($a >= $b) { continue; }`, which differs for `NAN` and for arrays with different keys                                  |
| `use-compound-assignment`, `prefer-null-coalescing-assignment` | call a function in `$list[f()] = $list[f()] + 1` once and not twice                                                                                  |
| `no-redundant-nullsafe`                                        | writes `$user?->{$user->key()} ?? 1` with `->`, and the call on `null` is then an error                                                              |
| `no-protected-in-final`                                        | makes a property private that a trait declares as protected, which PHP refuses                                                                       |

rasp applies only the fixes on a tested list, so a fix of a new or rarely used rule is also left out.

## CSS and Less: a value with a plus sign stays a value of its own

In CSS and Less, Prettier 3.10.3 prints a space after the sign of a percentage that follows another value: `background-position: left +50%` becomes `left + 50%`, which is not valid CSS. rasp keeps the source. In SCSS the sign is an addition, and rasp prints `$a + 50%` like Prettier.

## Svelte: a comment after an expression is kept

prettier-plugin-svelte 4.2.0 removes a comment that follows the last token of an expression. rasp keeps it. After a `//` comment it also keeps the line break, as the closing `}` would otherwise be part of the comment. A comment after the last attribute stays inside the tag, where Prettier can move it into the text of the page.

With the source:

```text
{#if ready /* loaded */}x{/if}
{total // in cents
}
```

Prettier prints the following, and rasp prints the source:

```text
{#if ready}x{/if}
{total}
```

rasp also keeps other code that the plugin loses: the key of a renamed value with a default (`{#each list as { a: b = 1 }}`), all parts of `<svelte:element this="{a}{b}">`, the comments in `<svelte:options>`, and a text after `<!-- prettier-ignore -->` that stands before a script. An attribute with a double quote in its value, such as `generics='T extends "a" | "b"'`, keeps its single quotes, as the plugin would print double quotes inside double quotes. A destructured value of an empty block, such as `{#await task then { id }}{/await}`, stays, as reading it can fail. A block that holds only a space, such as `{#if a} {/if}`, keeps one space where the plugin prints two, and so does the text after a block element. A comment inside a pattern, such as `{#each a as { b /* c */ }}`, or in a `{@debug}` tag stays, where the plugin removes it. With `svelteSortOrder: "none"` a page that holds only a script is formatted, where the plugin prints an empty file. After a nested script or style with `<!-- prettier-ignore -->`, the next element is formatted, which the plugin leaves as written.

## Svelte: an ignored text at the end of its parent gets no blank line

A text below `<!-- prettier-ignore -->` stays as written. When it is the last thing in a block or an element, prettier-plugin-svelte 4.2.0 prints its last line break twice, so each run adds an empty line. rasp keeps such a text and prints the line break once.

With the source:

```text
{#if ready}
  <!-- prettier-ignore -->
  some   text
{/if}
```

Prettier prints the following, and rasp prints the source:

```text
{#if ready}
  <!-- prettier-ignore -->
  some   text

{/if}
```

## Svelte: a type parameter with a double quote keeps its single quotes

Prettier 3.10.3 puts double quotes around `generics='T extends { a: "b" }'`, and Svelte cannot read the tag any more. rasp keeps the single quotes.

## Svelte: content that is not code stays as written

prettier-plugin-svelte 4.2.0 formats a nested `<script type="text/template">` as JavaScript, so `<div>hi</div>` becomes `<div>hi</div>;` and the page shows the semicolon. It empties a `<pre>` or `<textarea>` that holds only blank lines or spaces, and it drops an empty place at the end of an array: `{#each a as [b = [1,,]]}` gives a list of one item instead of two. rasp keeps the script, the text and the length of the array.

Inside a `<pre>`, Prettier also indents the content of `{#if}`, `{#each}` and the other blocks and moves it to lines of its own, which adds spaces and line breaks to the text on the page. rasp keeps that text as it is.

## Svelte: a page with `preserveWhitespace` keeps its markup

With `<svelte:options preserveWhitespace />` every space and line break between two tags reaches the browser. prettier-plugin-svelte 4.2.0 joins and indents the text all the same, so `<p>a  b</p>` becomes `<p>a b</p>` and a space or a line break appears between elements that had none. rasp formats the scripts and styles of such a page where they stand, and leaves everything between them as written.

With the source:

```text
<svelte:options preserveWhitespace />
<p>a  b</p><script>
  let c=1
</script>
```

Prettier moves the script and changes the text, and rasp prints:

```text
<svelte:options preserveWhitespace />
<p>a  b</p><script>
  let c = 1;
</script>
```

## Svelte: a chain of calls in a block header stays on one line

prettier-plugin-svelte 4.2.0 prints the header of a block on one line, except that Prettier has already broken some chains of calls when the plugin joins the lines. rasp prints them on one line too. This is only about layout.

With the source:

```text
{#if unique && value.some((tag) => tag.toLowerCase() === contents.trim().toLowerCase())}
  <p>known</p>
{/if}
```

Prettier prints the following, and rasp prints the source:

```text
{#if unique && value.some((tag) => tag.toLowerCase() === contents
        .trim()
        .toLowerCase())}
  <p>known</p>
{/if}
```

## Svelte: a class that may be an object keeps its quotes

Svelte 5 reads `class={value}` with clsx, so an array or an object becomes a list of class names, and `class="{value}"` as its text. prettier-plugin-svelte 4.2.0 removes the quotes, which changes the classes of the element. On an element and on `<svelte:element>`, rasp removes them only when the value is always a text, a number or a boolean, such as `{on ? 'a' : ''}` or ``{`a ${b}`}``. A value that can be `null` or `undefined` keeps them too, as with a spread on the element it would add an empty `class`.

With the source:

```text
<div class="{classes}"></div>
```

Prettier prints the following, and rasp prints the source:

```text
<div class={classes}></div>
```

## Svelte: a space between words and an inline element after a block stays

prettier-plugin-svelte 4.2.0 drops the space in front of an inline element when the words before it follow a block element. The words then run into the element on the page.

With the source:

```text
<div>one</div>
tail words <b>two</b>
```

Prettier prints the following, and rasp prints the source:

```text
<div>one</div>
tail words<b>two</b>
```

## Svelte: a wrapped line of text gets no extra space

Text that follows a block element on its line and has to wrap gets a space at the start of its first line from prettier-plugin-svelte 4.2.0, which a second run removes again. rasp prints what the second run prints.

## Svelte: a string in a `style:` directive stays as written

prettier-plugin-svelte 4.2.0 wraps the value of a `style:` directive like text. In `style:background-image="url('data:image/svg+xml,...')"` this puts line breaks into the string, and the browser then ignores the whole value. rasp keeps a value that holds a quote as written, and wraps the others as the plugin does.

## Svelte: a space between words around a script or a style stays

prettier-plugin-svelte 4.2.0 moves the script of `Hello <script>let x = 1;</script>world` out of the text and drops the space, so the page shows `Helloworld`. rasp keeps the space.

## SCSS: a percentage taken away after a comment gets a space on both sides

Sass reads `1/**/-5%` as a subtraction. Prettier 3.10.3 prints `1 /**/-5%`, which Sass refuses as ambiguous. rasp prints `1 /**/ - 5%`, as it does for `1/**/-5px` and for `$a/* c */ -$b`.

## CSS, SCSS and Less: a dot between a number and a unit stays

`1.x` is no number with a unit. Prettier 3.10.3 prints `1x`, which is another value. rasp keeps `1.x`.

## Less: a number with two dots stays

Prettier 3.10.3 prints `s: 1.0.0*2` as `s: 1.0 * 2` and loses a part of the text. rasp keeps `1.0.0*2`.

## CSS, SCSS and Less: a rule that would become front matter is refused

A file that starts with a blank line or a space and then `---` has no front matter, so `---` is a selector there. Prettier 3.10.3 removes the space, and when a second line with `---` follows, the next run reads both lines as front matter. rasp reports an error and leaves the file as it is.

## Svelte: a pattern at the start of an expression keeps its parentheses

```text
{(/a/.test(name))}
```

prettier-plugin-svelte 4.2.0 prints `{/a/.test(name)}`. Svelte reads `{/` as the end of a block, so the page no longer compiles. rasp keeps the parentheses.

## Svelte: an await block whose result has no name is refused

```text
{#await load() then 1}
  <p>done</p>
{/await}
```

Svelte 5 reports an error, because the result of the promise needs a name or a pattern. rasp names the place and leaves the file as it is.

## Svelte: a wide space at an end of the file becomes an entity

rasp and prettier-plugin-svelte 4.2.0 move a script or style that stands behind the text to the top, or a style before it to the end. Then a no-break space, another wide space or a byte order mark that was next to it can become the first or the last character of the file, and Svelte drops these characters there, so the text loses its space. The plugin keeps the character, and Svelte drops it. rasp writes `&nbsp;` for a no-break space and a number such as `&#8195;` for the others, which Svelte keeps. Everywhere else the character stays as it is.

## CSS, SCSS and Less: a slash apart from the next sign stays apart

A slash and a second slash or a star with a space between them are two signs. Prettier 3.10.3 removes the space in some places, and the rest of the line or of the file becomes a comment. rasp keeps one space.

With the source:

```text
a {
  b: c(/ /d);
}
```

Prettier prints the following, where `// d);` is a comment in Less and the parenthesis never closes:

```text
a {
  b: c(// d);
}
```

rasp prints:

```text
a {
  b: c(/ /d);
}
```

## Less: the dot of a division stays

In Less 4, `./` divides everywhere and `/` divides only in parentheses. Prettier 3.10.3 takes the dot in `3./2` for the end of a number and drops it, so `.box(3./2)` passes `3/2` instead of `1.5`. rasp keeps the dot.

## Less: a doubled minus stays glued

Less reads `(@a)--1px` as `@a` minus `-1px`, and `(@a) --1px` as a list of two values. Prettier 3.10.3 adds the space after a parenthesis or a call. rasp adds none.

## SCSS: a space after a minus that decides the value stays

Sass 1 divides in `1 / - 2`, which gives `-0.5`, and it reads `1 / -2` as two numbers with a slash between them. Sass 2 reads both as two numbers. Every version reads `- -$a` as a number and `--$a` as a name. Prettier 3.10.3 removes the space after the minus in these cases. rasp keeps it between two numbers written out around a slash, also where parentheses would divide anyway, and between two minus signs. Everywhere else it removes it, as in `- 2deg` and `$a / - 2`.

## Shell: `lint --fix` leaves out fixes that can change the script

ShellCheck 0.12.0 offers fixes for a person to review, and most of them change what a script does. rasp reports these findings, and `lint --fix` leaves the script as it is:

```sh
files="a b"
rm -f $files

# with the fix of SC2086, which removes one file named "a b"
rm -f "$files"
```

`lint --fix` applies two fixes. `` `date` `` becomes `$(date)` (SC2006) when the command between the backticks holds no backslash, no `#` and no `case` and does not start with a parenthesis: ``"`basename \"$name\"`"`` and `"$(basename \"$name\")"` are different commands. `$name` becomes `${name}` (SC2250) when the project turns that rule on.

## Markdown: the label of a link stays as written

A reference such as `[a\_b]` finds its definition by the label as it is written, with its backslashes. Prettier 3.10.3 removes the backslash from the definition but not from the text, and doubles a backslash that escapes nothing, so the link is gone from the page.

With the source:

```md
See [a\_b] and [c\d].

[a\_b]: /b
[c\d]: /d
```

Prettier prints:

```text
See [a\_b] and [c\d].

[a_b]: /b
[c\\d]: /d
```

rasp prints the source.

## Markdown: the section name of an Internet-Draft stays on its line

Drafts of internet standards are often written in Markdown for kramdown-rfc. Their front matter has no closing line of its own: it ends where the line `--- abstract` starts the first section. Prettier 3.10.3 takes the dashes for the end of the front matter and prints the name of the section as a code block, so the draft no longer builds.

With the source:

```text
---
title: A

--- abstract

Text.
```

Prettier prints:

````text
---
title: A
---

```
abstract
```

Text.
````

rasp keeps `--- abstract` as it is.

## Markdown: a long rule on the first line is no front matter

Front matter opens with exactly three dashes. Prettier 3.10.3 also takes a first line of four or more dashes for its start. The end is then the first three dashes of the next such line, and the rest of that line becomes a list item without text.

With the source:

```text
----

text

----

more
```

Prettier prints:

```text
----

text

---

-

more
```

rasp prints:

```text
***

text

---

more
```

## Markdown: a list item that holds only dashes stays a list item

Prettier 3.10.3 writes every list with `-` as its marker. An item whose text is `--` then becomes `- --`, which is a horizontal rule, and the list is cut in two:

```text
* one
* --
* two
```

rasp uses `*` for such a list, so nothing changes in the example. A list with an item `**` gets `-`.

## Markdown: a nested list keeps the blank line above it

A numbered list that starts with another number than 1 needs a blank line above it, or it is text. Inside a list item, Prettier 3.10.3 removes the blank line between a template tag, a formula or a link definition and the list below it.

With the source:

```md
- a

  {% endraw %}

  4. b
```

Prettier prints the following, where the number is part of a paragraph:

```text
- a

  {% endraw %}
  4. b
```

rasp prints the source.

## Markdown: content of a list item below a template tag stays there

Jekyll, Hugo and Go templates replace a line such as `{% if a %}` before anything reads the Markdown, so an indented block below the tag still belongs to the list item above it. Prettier 3.10.3 ends the list at the tag and moves the block to the first column, which takes it out of the item. rasp prints such a list as written, with its tags. When a tag is the last line of a list item and text follows directly below it, Prettier puts a blank line between them, which takes the text out of the item. rasp adds none.

With the source:

```text
- a
{% if b %}
  - c
{% endif %}
```

Prettier prints the following, rasp keeps the source:

```text
- a
{% if b %}
- c
{% endif %}
```

## GraphQL: a text value keeps the spaces at its ends

In a `"""` string, GraphQL drops the common indentation and the blank lines at both ends. Other spaces at the start and at the end of a line are part of the value. Prettier 3.10.3 removes them, which changes what a query or a default value sends.

With the source:

```text
{
  search(prefix: """  a""")
}
```

Prettier prints:

```text
{
  search(
    prefix: """
    a
    """
  )
}
```

rasp prints such a value as it is written. In a description these spaces mean nothing, so rasp removes them as Prettier does.

## Shader headers named `.sh` are left alone

bgfx projects name the shared part of their shaders `.sh`. shfmt 3.15.0 reads this header as a shell script:

```text
uniform vec4 u_params[2];

#define u_time u_params[0].x
```

and removes the semicolon, after which the shader no longer compiles:

```text
uniform vec4 u_params[2]

#define u_time u_params[0].x
```

rasp neither formats nor lints a file without a `#!` line that starts with a C comment, or that has a line starting with `#include <`, `#include "`, `#define`, `#ifdef` or `#ifndef` before any here-document.

## HTML: expressions of a Fluid template stay as written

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

## Markdown: a hard line break beside a template tag stays

Two spaces at the end of a line are a line break on the page. Prettier 3.10.3 reads a line that starts with a `{{ }}` or `{% %}` tag as a block of its own and drops the spaces after it and before it. Jekyll and Hugo fill in the tag before or while they read the Markdown, so the break is lost on their pages. rasp keeps it.

With the source, where the first two lines end with two spaces:

```text
{{ page.author }}
{{ page.date }}
Berlin
```

Prettier prints the lines without the spaces. rasp prints them as they are.

## Markdown: the line that opens a code block keeps its backslashes and entities

Tools such as test runners and documentation generators read the text behind the opening fence themselves. Prettier 3.10.3 removes the backslash before a punctuation character there and replaces entities.

With the source:

````text
```run id:\[a\] b&amp;c
a
```
````

Prettier prints the first line as ` ```run id:[a] b&c `. rasp prints it as written.

## Vue: a function as event handler stays as written

Vue calls a function that is the whole event handler. Prettier 3.10.3 moves a longer one to a line of its own and ends the statements in it with a `;`. Vue 3.5 reads a handler that holds a `;` as statements and does not call the function, and Vue 2.7 does not compile a function without a name that starts on a new line.

With the source:

```vue
<button @click="function save(event) { send(event) }">Save</button>
```

Prettier prints:

```vue
<button
  @click="
    function save(event) {
      send(event);
    }
  "
>
  Save
</button>
```

and Vue 3.5 no longer calls `send`. rasp leaves the handler as it is. A function in parentheses is formatted and keeps them.

## HTML: an event handler with an HTML comment stays as written

A browser reads `<!--` anywhere in the code of an attribute such as `onclick` as the start of a comment, and `-->` at the start of a line too. The code printed on one line would hide what follows, so rasp leaves the value of such an attribute as it is and formats the rest of the page. `i --> 0` inside a line is a subtraction and is formatted.

## Vue: a cast in an event handler has parentheses

Where Vue caches the handlers of a page, it turns `@click="save"` into `(...args) => (save && save(...args))`, and it copies the text of the handler to both places. Prettier 3.10.3 removes the parentheses of `(save as any)`, so the page becomes `save as any(...args)` and no longer compiles. rasp prints the parentheses around a name or a property with `as` or `satisfies`, also when the source has none.

With the source:

```vue
<script setup lang="ts">
const save = () => {};
</script>

<template>
  <button @click="(save as any)">Save</button>
</template>
```

Prettier prints `@click="save as any"`, and rasp prints the source.

## SCSS: a plus before an interpolation has a space on both sides

Sass 2 rejects `$a +#{$b}`, because it could be a sum or a list of two values. Prettier 3.10.3 prints `$a+#{$b}` that way, and a file that compiled before no longer does. rasp prints `$a + #{$b}`.

## SCSS: the parentheses after a negated `@supports` condition stay together

Sass accepts no line break between the two closing parentheses of `(not (...))`. Prettier 3.10.3 breaks a long condition there, and the file no longer compiles. rasp breaks only inside the inner parentheses.

## JavaScript: a line comment behind the `(` of a named function stays there

```text
function sum( // both must be numbers
  first, second) {
  return first + second;
}
```

Prettier 3.10.3 moves the comment behind the `{`, and a second run moves it into the body:

```js
function sum(first, second) {
  // both must be numbers
  return first + second;
}
```

rasp leaves it with the parameters:

```js
function sum( // both must be numbers
  first,
  second,
) {
  return first + second;
}
```

## TypeScript: two line comments around a `;` stay two comments

```text
type Id = string // from the API
; // eslint-disable-line
```

Prettier 3.10.3 joins them for type aliases and the members of interfaces, so the second one no longer works: `type Id = string; // from the API // eslint-disable-line`. rasp starts a new line for the second one, as Prettier does after other statements:

```ts
type Id = string; // from the API
// eslint-disable-line
```

## TypeScript: a line comment before the `=` of a type alias gets its own line

```text
type Id // from the API
  = Brand<string>;
```

Prettier 3.10.3 needs two runs. The first one prints `type Id = // from the API` with the type below it, and the second one moves the comment to a line of its own. rasp prints that at once:

```ts
type Id =
  // from the API
  Brand<string>;
```

## TypeScript: a class member with `const` and an optional rest parameter are refused

```text
class A {
  static const limit = 1;
}
function join(...parts?: string[]) {}
```

Prettier 3.10.3 drops the word `const` and the `?`, so a part of the file is gone. TypeScript accepts neither of the two (TS1248 and TS1047), so no working file holds them. rasp names the file and leaves it as it is.

## JSX: a comment at the end of a nested closing tag stays in the tag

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

## JavaScript and TypeScript: a comment that ends a line does not move in front of a token that needs its line

```ts
class Shop {
  static // from the API
  async load() {}
}

type Id = Shop[/*
 */
"id"];
```

Prettier 3.10.3 prints `static async // from the API` with `load() {}` on the next line, which is a property `async` and a method `load`. The same happens behind `static` with `override`, `readonly`, `accessor` and `abstract`. A comment behind `async *` or `async [` stays there, as in Prettier.

Prettier prints the comment of the type in front of the `[`. The code is then a type `Shop` and a separate array. In front of `extends` in a conditional type and `is` in a type predicate without `asserts`, the result does not parse.

The same happens to a multi-line comment in the brackets of an array type, as in `Shop[/* ... */][]`.

rasp leaves these comments where they are, also where Prettier's result would be valid.

A comment on its own line behind the last type of `(A | B)["id"]` stays in the parentheses. Prettier moves it into the brackets.

## JavaScript and TypeScript: an ignored expression that needs its parentheses keeps the comment inside them

```js
if (
  (a  ,  b // prettier-ignore
  )
)
  c();

(new   Shop // prettier-ignore
)(1);
```

Prettier 3.10.3 prints the comment behind the `)` in the first statement. In the second one it leaves out the parentheses, so `Shop` takes the `(1)` as its own arguments. rasp keeps the parentheses with the comment inside, so that the next run still finds the ignored code.

## YAML: an empty key keeps its question mark

```yaml
? a # comment
?
```

This mapping has two entries without a value: `a` and an empty key. Prettier 3.10.3 prints the second one as `:`, which makes it the value of `a`, so one entry is gone. It also prints `? ` and `: b` on two lines as `: b`, and `{ ? : b }` as `{ : b }`. That is YAML 1.2, but the parsers of Python, Ruby and Go, among others, stop at a line that starts with `:`. rasp keeps the `?` in all of them.

## YAML: a second byte order mark stays

Prettier 3.10.3 drops every byte order mark at the start of a file but one. For the parser of Python the second one belongs to the first key, so the key gets another name. rasp prints as many as the file has. libyaml also skips a byte order mark at the start of any line. A text that starts with an indented mark therefore goes on the `---` line, and rasp reports a file whose first key starts with one and leaves it as it is.

## YAML: a key over several lines that starts with a question mark gets no other

In `{ ?a` and `b: 1 }` on two lines, Prettier 3.10.3 prints the key as `? ?a` over two lines, which the YAML parser of Python rejects. It prints a key whose second line is only a `:` in a form it cannot read any more itself. rasp prints both without the `?`, on as many lines as the source has.

## YAML: a text that looks like a document marker never starts a line

```yaml
!name # comment
 --- text
```

The text is `--- text`. Prettier 3.10.3 prints it at the start of the line, where `---` starts a new document. rasp keeps one space in front of it. The same holds for `...`.

## YAML: a comment behind an empty pair in brackets keeps its space

Prettier 3.10.3 prints `[: # comment` as `: ,# comment`, and a `#` directly behind other text is no comment. rasp prints `: , # comment`.

## YAML: spaces at the end of a file below `|+` stay

When a file ends with a line of only spaces directly below `|+` or `>+`, some YAML parsers read an empty text and others a line break. Prettier 3.10.3 replaces the spaces with a line break, which changes the text for the first group. rasp leaves the line as it is.

## GraphQL: control characters in a string stay escaped

Prettier 3.10.3 prints `"\b"` and `"\u0000"` as the raw control characters, which older GraphQL parsers do not allow in a file. rasp prints `\b`, `\f`, `\n` and `\r`, and every other control character except the tab as `\u` with four digits.

## YAML: a key keeps its tag or anchor when a comment follows it

```yaml
? !name # comment
  key
```

Prettier 3.10.3 prints `!name # comment` and `key:` below it, which tags the whole mapping instead of the key. rasp keeps the `?`. In a `!!set`, the keys `-` and `?` stay `-:` and `?:`, because `? -` is a list.

## Markdown: text between two rules stays as written

```md
---

Some text

---
```

Prettier 3.10.3 takes this start of a page for front matter and removes the empty lines, which turns the text into a heading for every tool that reads two rules here. rasp leaves the block as written when it holds a text and no keys, and also when an empty line opens it and no key follows, as in a title between two rules.

## PHP: a page without an opening tag of PHP is never turned into code

PHP reads `<?php` only when a space or a line break follows, so it sends `<?php/** a */ echo 1;` to the browser as text. mago 1.66.3 reads the tag anyway and prints `<?php /** a */`, which starts to run the code. rasp leaves such a file as it is and reports it.

## Terraform: a comment before a label is never dropped

terraform 1.17.3 formats `resource /* why */ "a" "b" {}` as `resource "a" "b" {}`. rasp leaves the file as it is and reports the word it would lose.

## Rust: a file with a string rustfmt would change stays as written

rustfmt 1.11.0 moves the lines of a string inside a macro call with braces, such as `html! { <p>"one` with the string going on in the next line, and so changes its text. rasp compares every string that has a line break and leaves the file as it is, with a message.

## Swift: comments between imports stay

swift-format 6.4.4 sorts imports, and it drops the comments between them when nothing follows the last import. rasp then formats the file without sorting its imports. swift-format also puts a comment on the wrong line when a file has Windows line endings, so rasp gives it the file with `\n`. A formatted Swift file has `\n` line endings; a file that needs no other change keeps its own.

## Protocol Buffers: a formatted file has one kind of line ending

buf 1.76.0 keeps `\r\n` inside comments and writes `\n` everywhere else. rasp writes `\n` everywhere, and a file that needs no other change keeps its own line endings.

## Shell, Swift, Dart, Rust and PHP: a file that would lose a comment stays as written

rasp compares the comments before and after the official formatter. When every word of a comment is gone, from the comments and from the whole file, rasp leaves the file as it is and names the comment. A comment that loses only some of its words is not noticed. `minify = true` in `[fmt.shell]` removes comments on purpose, so nothing is compared there.

## Ruby: a file that would lose a comment stays as written

RuboCop's layout rules delete a comment between the block arguments, as in `{ | # why` with `line|` below it. rasp reports the file and leaves it as it is.

## Rust: a macro call with empty angle brackets stays as written

rustfmt drops `<>` from the arguments of a macro, so `m!(F<>)` becomes `m!(F)` and the macro receives other tokens. rasp reports the file and leaves it as it is.

## Swift: a file whose comment would be printed twice stays as written

swift-format 6.4.4 prints a comment of several lines between a name and its arguments, `e /* a` and `b */ ()`, two times. rasp reports the file and leaves it as it is.

## Shell: a here-document whose end mark starts with a hyphen stays as written

shfmt 3.15.0 prints `cat << -E` as `cat <<-E`. The shell then looks for the end mark `E` instead of `-E` and reads the rest of the script as text. rasp reports the file and leaves it as it is. With quotes, `cat << '-E'`, the file is formatted.

## Protocol Buffers: a file with an unfinished field stays as written

buf 1.76.0 accepts a field without a number, such as `D =`, and prints it without the `=`. It also drops a `+` or `-` that stands alone. rasp reports the file and leaves it as it is.

## Markdown: brackets with two spaces do not become a task box

GitHub reads `- [ ] text` as a task and `- [  ] text`, with two spaces, as text. Prettier 3.10.3 prints the second as the first, which adds a box to the page. rasp keeps the two spaces.

## Python: a `# fmt: off` block of only comments keeps its blank lines

Ruff 0.17.7 adds blank lines above the `# fmt: on` of such a block at the end of the code, and more with every run. rasp keeps the number of blank lines of the source.

## Go: a build constraint without effect never takes effect

```go
package p

// +build linux
```

Go ignores a build constraint below the package clause, and a `// +build` line without an empty line below it. `gofmt` moves both to the top of the file, where they take effect, so the file is no longer part of the build on other systems. rasp reports such a file and leaves it as it is.

## Python: eight inputs are refused because Ruff would break them

Ruff 0.17.7 removes the empty line below a backslash in a `# fmt: off` block, which joins two statements into one. It also drops the brackets in `for (  # comment` when the loop target is a tuple in brackets of its own, and the result is not Python any more. A comment between the star and the name of a type parameter (`def f[*  # comment`) disappears, and so does a comment behind `{x=!r`, also when another one stands in front of the `!`. Ruff's own checks fail on a comment beside a conversion that has a format, `{x!r  # comment` and `:>3}` below it. A comment between `await` and a value in brackets loses the outer brackets, and the result is not Python. The same happens behind `yield`: `x = (yield  # comment` with `(a, b))` below becomes two statements. `with ((a, b)): pass` enters one tuple, and Ruff prints `with (a, b):`, which enters `a` and `b`. `with ((a := b),): pass` enters `b`, and Ruff prints `with (a := b,):`, which enters a tuple. A long value that starts with a star and is no tuple, `b = *a * 1 …`, gets brackets that Python does not allow there. rasp reports these files and leaves them as they are.

## Markdown: three empty lists in each other do not become a rule

`- * *` is a list in a list in a list. Prettier 3.10.3 prints `- - -`, which is a horizontal rule. rasp prints `* - -`.

## Markdown: a line of stars that would join into a rule gets a backslash

`**` with `*` on the next line is a text. Prettier 3.10.3 prints `** *`, which is a horizontal rule. rasp prints `\** *`. A line of `---` in emphasis gets a backslash too, as it does outside emphasis, because without its indent it makes a heading of the line above.

## Markdown: two lists in one item keep the empty line between them

```md
- a
  1. b

  - c
```

Prettier 3.10.3 removes the empty line, and `a` is no longer a paragraph of its own on the page. rasp keeps it.

## Rust: code never moves into a comment

rustfmt 1.11.0 prints `fn a(/* b */ // c` with `x: S) {}` on the next line as `fn a(/* b */ // c x: S`, so the parameter becomes a part of the comment. When rustfmt would turn code into a comment or a comment into code, rasp reports an error and leaves the file as it is.

## Kotlin: code never moves into a comment

ktlint 2.0.0 prints `fun a(): B // c` with `= d()` on the next line as `fun a(): B // c = d()`, so the function loses its body. When a formatter for Kotlin, Java, Swift, Dart, PHP, Ruby or shell would make code a part of a comment, rasp names the comment, reports an error and leaves the file as it is.

## Markdown: text below a template tag never swallows the next list item

```md
1. a
{% x %}
b
2. c
```

GitHub shows two items. Prettier 3.10.3 prints `b 2. c` on one line, and the second item is gone. rasp prints such a list as written, up to the next empty line. The same holds for a list with an HTML tag such as `<br>` on the line below it. Text below an indented line that follows a tag gets no empty line either.

## Markdown: text below a quote in a list item stays outside of the quote

```md
- > a
  >
  b
```

Prettier 3.10.3 removes the line with only `>`, and `b` continues the quote. rasp keeps the line. An empty line above a nested list in the last item stays too, when it is the only one in the list: without it the items lose their paragraphs.

## Markdown: emphasis that readers pair differently stays as written

`**t*>*>` holds one emphasis for CommonMark and GitHub and two for the parser of Prettier 3.10.3, which prints `_*t*>_>`. After that every reader finds two. rasp prints the paragraph as written when the rule for runs of three applies to the length of a whole run.

## Markdown: a link in the brackets of an open link keeps its backslashes

`[a]([b](c\))` is a text with one link. Prettier 3.10.3 prints `[a]([b](<c)>)`, which is a link to `[b](<c)>`. rasp prints the target as written.

## Markdown: a link definition with a caret below another definition keeps its indent

`[^1]: y` with four spaces below `[r]: x` defines a link. Without the spaces it is a footnote. rasp keeps the spaces, Prettier 3.10.3 does not.

## Markdown: a line with one pipe ends a table

A line that holds only `|` below a table is a text for GitHub, and so are the lines below it. Prettier 3.10.3 prints them as rows. rasp prints them as written.

## Markdown: a dash text in a list gets a backslash when no marker is safe

`--` in two lists that follow each other makes a rule with `-` and a rule with `*`. rasp prints `- \--`.

## YAML: an ignored text keeps its empty lines

```yaml
# prettier-ignore
b: |+
  t


```

The empty lines are a part of the value. Prettier 3.10.3 removes them and the last line break at the end of a file. rasp prints them.

## YAML: an alias alone on its line that ends with a colon is refused

YAML 1.2 reads `*a:` as an alias with the name `a:`, and PyYAML reads it as the key `*a`. Prettier 3.10.3 moves such a line behind the key above it, where PyYAML fails. rasp reports an error and leaves the file as it is. `*a :` is a key for every parser.

## TOML: a carriage return without a line feed in a string is refused

TOML allows no such character in a string, and Python's `tomllib` rejects it. As a line break it would change the value. rasp reports an error and leaves the file as it is.

## Rust: four inputs are refused because rustfmt would break them

rustfmt 1.11.0 prints `impl A { pub type B = impl C; }` without the `pub`. In a macro call it prints `const _` with a comment and `: u` below as `:: u`, which is a path, and `const D:/* e */ ::F = 1;` gets a second colon in front of the comment. From `(#[cfg(a)] (1))` it removes the inner parentheses together with the attribute. rasp reports these files and leaves them as they are.

## Protocol Buffers: a broken file that buf would grow is refused

buf 1.76.0 prints `option (a) = <` with an open comment behind it with a second bracket and the comment twice, and every further run adds another one. When the formatted text holds more brackets or repeats a word, rasp reports an error and leaves the file as it is.

## Markdown: a written entity in an address or a title keeps its ampersand as an entity

`[a](b?x&amp;quot;)` holds the text `&quot;` in its address. Prettier 3.10.3 prints `\&quot;`, which GitHub reads as a quotation mark, because it reads entities before backslashes. rasp prints `&amp;quot;`.

## Markdown: a rule below a template tag stays a rule

Prettier 3.10.3 prints `***` below `{% endif %}` as `---`, and the line with the tag becomes a heading on GitHub. rasp keeps `***` and `___` there and prints every other rule than `---` as `***`.

## YAML: all lines of an ignored part move with their parent

```text
steps:
- name: a
  # prettier-ignore
  with:
  - x
  - y
```

Prettier 3.10.3 indents the list below `steps` and moves only the first line of the ignored part with it, so `x` and `y` become steps and `with` is empty. A text such as `b: |2` gets more spaces in its value the same way. rasp moves every line of an ignored part by the same number of columns and changes nothing else in it.

## YAML: a flow key with a value over several lines keeps its `?`

```text
? [o: a
  A]
: 0
```

A key without `?` has to fit on one line. rasp keeps the `?` where a text inside the key keeps its line breaks.

## CSS, SCSS and Less: a file that would lose a sign or a letter is refused

After formatting, rasp compares how often each sign and letter stands in both texts. Blanks, commas, semicolons, quotes, backslashes, digits and dots are free to change, and so are the exponent of a number and the marks `<!--` and `-->`. For any other difference, such as `b: (;>>>{})`, which would lose two `>`, rasp reports an error and leaves the file as it is. Prettier 3.10.3 has no such check. The check is off for files with front matter and with sorted Tailwind classes, and it does not cover CSS in JavaScript templates. The styles of a Vue, Svelte, Astro or HTML file count too, in a `<style>` block and in a `style` attribute, and so do the CSS and HTML code blocks of a Markdown file: when one of them would lose a sign, the whole file is refused, and the message names the line where those styles start. It leaves the line out when rasp reads the styles from a copy, as in a file with CRLF line ends or in an indented code block. In a script, an HTML or Markdown template with such styles stays as written, like one that does not parse, and rasp formats the rest.

## Markdown: a task box on a line of its own does not move

GitHub reads `[ ]` as a task box only when it follows the list marker on the same line and a blank and text follow it on that line. Prettier joins `-` with a `[ ] a` on the next line, and `- [x]` with the text below it, and both turn plain text into a task. rasp keeps those line breaks.

## Markdown: a list below a line that only looks like a tag stays as written

`<0>` is no tag on GitHub, but Prettier reads such a line as an HTML block. rasp prints a list below such a line with its own blank lines and indents, because a moved marker would join the text or leave the list.

## Markdown: a title line that would open a block keeps an indent

When a line in the title of a link or a definition starts with `>`, `#` or another block marker, rasp puts four spaces before it. Prettier drops the indent, and the line then opens a quote or a heading.

## Markdown: a blank link address in the brackets of an open link keeps its blank

`[]([]( ))` stays as written. Prettier prints `[]([]())`, which readers pair differently.

## Markdown: an ignore comment in a list item keeps the empty line below it

`<!-- prettier-ignore -->` and the block below it stay apart when the source has an empty line between them. Without it the item becomes a tight one.

## YAML: a byte order mark that starts a later line of a text is refused

Readers disagree whether a byte order mark at the start of a line belongs to the text. rasp refuses a plain text at the top of a document that has one at the start of a later line, and a file that starts with two of them and an indent.
