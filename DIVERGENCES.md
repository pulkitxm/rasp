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

## YAML: an empty line in front of `---` stays

```yaml
port: 48080

--- # database
url: x
```

Prettier 3.10.3 removes the empty line in front of `---` after some values and keeps it after others. rasp keeps it everywhere, as one empty line, and never adds one.

## YAML: an empty line between a flow collection and a comment stays

Prettier 3.10.3 removes the empty line between a file that is only `{}` or `[]` and the comment below it. rasp keeps it.

## YAML: an ignored block text keeps the blank lines at its end

A `|+` or `>+` block keeps the blank lines after its text as part of the value. With the source:

```text
a:
  # prettier-ignore
  b: |+
    x


c: 1
```

the value of `b` is `x` and three line breaks. Prettier 3.10.3 drops the blank lines, which leaves one line break. rasp writes the ignored entry with them. The same holds for spaces at the end of the last line and for a block at the end of the file.

## YAML: a comment that ignores the first entry ignores that entry only

With the source:

```text
a:
  # prettier-ignore
  - [b,   c]
  - [d,   e]
```

Prettier 3.10.3 leaves the whole list as written. rasp leaves the first entry and writes the second as `- [d, e]`, as both do when the comment is above a later entry. The same holds for the keys of a mapping.

## YAML: a question mark without a key stays

An entry can have a question mark and no key. With the source:

```text
? |
  text
?
b: 1
```

Prettier 3.10.3 writes the third line as `:`, which makes it the value of the entry above, so one entry is gone. rasp keeps the `?`. It also keeps the `:` below a `|+` or `>+` key, because the blank lines after it would become part of the key.

## YAML: an entry of a flow list that ends in two colons stays

In `[fe80::, b]` the first entry is the key `fe80:` without a value. Prettier 3.10.3 writes `[? fe80:, b]`, which is the key `fe80` for a YAML parser. rasp leaves the two colons as they are. A space behind them stays too, because libyaml can read `[fe80:: ]` but not `[fe80::]`.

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

## Swift: case patterns keep their labels

Two cases of an enum may have the same name and differ only in their labels. swift-format 6.4.4 has the rule `NoLabelsInCasePatterns`, which removes a label that repeats the name of its variable. Without the label the pattern matches the first case of that name. The Swift compiler accepts the result with a warning, and the program takes the wrong branch.

With the source:

```swift
enum Shape {
  case box(x: Int)
  case box(y: Int)
}

func name(_ shape: Shape) -> String {
  switch shape {
  case .box(x: let x): return "x \(x)"
  case .box(y: let y): return "y \(y)"
  }
}
```

swift-format prints `case .box(let x)` and `case .box(let y)`, and `name(.box(y: 1))` then returns `x 1` instead of `y 1`. For `case let .box(x: x)` it writes `case .box(x: let x)` on the first run and loses the label on the second.

rasp keeps every label, so one run is enough and the program stays the same.

## Swift: a property that only limits its setter stays public

swift-format 6.4.4 has the rule `NoAccessLevelOnExtensionDeclaration`, which moves the access level of an extension to its members. It leaves out every member that already has one, and reads `private(set)` as one, although that only limits who may write the property.

With the source:

```swift
public extension Counter {
  internal(set) var count: Int {
    get { stored }
    set { stored = newValue }
  }
}
```

swift-format prints `extension Counter` and `internal(set) var count`, so other modules no longer see `count`. In front of a member that is `open` it writes a second access level, which does not compile.

rasp prints `public internal(set) var count` and leaves an `open` member as it is.

## Swift: a long range stays one expression

When a range such as `(a)...(b)` does not fit on its line, swift-format 6.4.4 can break the line before the operator. An operator with a space before it and none after it is a prefix operator, so the second line becomes a statement of its own. The Swift compiler accepts that with a warning, and the variable holds only the first value.

With the source, at a line length of 40:

```swift
let range = (first.lowerBound + offset)...(first.upperBound + offset)
```

swift-format prints the following, where `range` is an `Int` and not a `ClosedRange<Int>`:

```swift
let range =
  (first.lowerBound + offset)
  ...(first.upperBound + offset)
```

rasp breaks the line inside the parentheses, or lets it be too long.

## Swift: attributes inside `#if` keep their lines

swift-format 6.4.4 joins the line after `#endif` to it when the condition holds attributes, and joins the whole condition to one line before an `import`. The compiler rejects both.

With the source:

```swift
#if compiler(>=6.3)
  @inline(always)
#endif
@inlinable
func run() {}
```

swift-format prints `#endif@inlinable` when `respectsExistingLineBreaks` is off. rasp keeps the line break, as later versions of swift-format do.

## Swift: files that do not parse

SwiftLint 0.65.1 lints a file that is not valid Swift: it guesses the tree and reports what it finds in the guess. rasp reports one error, `swiftlint/syntax_error`, with the place where the code stops being Swift, and no other finding for that file. The compiler rejects such a file too, so the findings of a guess do not help.

Code that only this compiler does not read is no error. The compiler skips a branch such as `#if compiler(>=7)` without reading it, so rasp leaves it out when it does not parse, and reports nothing about the lines of that branch. Rules whose findings depend on code that the branch may hold, such as `unused_parameter`, report nothing in that file, and rasp names them. SwiftLint reports what it finds in its guess of the branch. `rasp lint --fix` and `rasp fmt` leave such a file as it is.

## Swift: a named file that `.swiftlint.yml` leaves out

`swiftlint lint Pods/a.swift` lints the file even when `excluded` holds `Pods`, unless `--force-exclude` is given. rasp always works as with `--force-exclude`, and applies `included` to named files as well, because Git hooks name every staged file and must not change vendored or generated code. When that leaves out every Swift file of a run, rasp says so.

## Swift: a `.swiftlint.yml` below the root

People run SwiftLint in the folder that holds their `.swiftlint.yml`, and rasp runs at the root of the repository. When the root has no `.swiftlint.yml`, rasp treats the topmost folder that has one as SwiftLint does when it runs there: `included`, `excluded`, `parent_config`, `child_config`, `baseline`, `warning_threshold`, `strict` and `lenient` apply to that folder. SwiftLint started at the root ignores these settings of the file, and so lints folders such as `ios/Pods` that the file leaves out.

Two patterns differ as well. `included: ["Sources/.*"]` lints the whole project in SwiftLint, because `.*` also matches `..`; in rasp it names the hidden entries of `Sources`. A remote `parent_config` or `child_config` is an error in rasp, because `rasp lint` does not download configurations.

## Swift: `OmitExplicitReturns` keeps a `return` that a result builder could read

swift-format, with the rule `OmitExplicitReturns` turned on, removes every `return` that is the only statement of its body. An explicit `return` also switches a result builder off, so removing it can change what the program prints: with `func g(@B _ c: () -> Int)`, `g { return 3 }` passes 3 and `g { 3 }` passes what the builder makes of 3. rasp therefore keeps the `return` in closures, in declarations with attributes and in members of a type or extension that adopts something.

## Swift: a `.swiftlint.yml` that cannot be read

When a configuration contradicts itself (`only_rules` next to `disabled_rules` or `opt_in_rules`, one rule under two names, a cycle of files), rasp does what SwiftLint does: it says so and lints with the default configuration. `rasp lint --fix` changes no Swift file then and exits with code 2, because the default configuration knows nothing of `excluded`. A contradiction in a nested file stops SwiftLint with a crash; rasp lints the other folders, names the file and reports the run as incomplete.

When a file cannot be read at all, SwiftLint uses the default configuration too, or crashes: invalid YAML, a remote file that cannot be loaded, `strict` together with `lenient`. rasp then lints no Swift file below the folder of that configuration, says why and reports the run as incomplete, because the default configuration would also report the folders and rules that the file turns off. The exit code is 2 whenever a Swift file was not linted or not fixed, also when a folder was named on the command line, and the summary says `incomplete`. A file with a syntax error is the one exception: it is reported as an error finding in that file, so the exit code is 1.

SwiftLint drops a whole list, such as `excluded`, without a word when one of its entries is empty. rasp ignores only that entry and says so. SwiftLint also drops a custom rule that it cannot read, with a warning; rasp runs the other rules and reports the run as incomplete.

## Swift: projects with `.swiftformat`

`.swiftformat` belongs to SwiftFormat, another formatter with other rules, which nobody has ported. rasp leaves the Swift files of such a project as they are unless it also has a `.swift-format`, names each of them in a warning and counts it as skipped. The exit code stays 0, also with `rasp fmt --check`; with `--strict` it is 2, for a CI job that must not pass a file that nobody checked. rasp does not translate the options, because most of them have no counterpart in swift-format and the result would be a third style.

## Swift: a file with Windows line endings gets the same layout

swift-format 6.4.4 takes the empty lines of such a file for something else. It drops the empty line between two functions and moves a comment of its own above the imports:

```swift
import Kt

// One.

func a() {
  b()
}

func c() {}
```

becomes

```swift
// One.

import Kt

func a() {
  b()
}
func c() {}
```

rasp prints what both print for the same file with Unix line endings: the source above, unchanged.

## Swift: where swift-format changes code or loses comments

swift-format 6.4.4 also deletes or moves some comments, breaks some code and needs a second run in some files. rasp keeps the comments and the code, and writes the text that further runs of swift-format settle on. When it cannot, it leaves the file as it is and says so. [PARITY.md](crates/rasp-swift/PARITY.md) lists every known case with an example, and does the same for the findings and fixes of SwiftLint 0.65.1.

With the source:

```swift
func save() {
  return;
  close()
}
```

swift-format prints the following, where `close()` is now the value that `return` takes, so it runs:

```swift
func save() {
  return
  close()
}
```

rasp prints the source as it is.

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
- In the pages of such a site, the files under `docs_dir` of the nearest `mkdocs.yml` or `zensical.toml`, content inside a list item is indented by at least four spaces, and a list that follows a line of text directly gets no blank line before it. A page without such a config is treated the same when one of the blocks above is indented by four spaces or more inside a list item. Text on the line below `[^1]:` stays there, as Python-Markdown reads it as the footnote. So does the line below `<!-- a --> text`, as the paragraph goes on there. Everywhere else lists look as Prettier prints them. A site in several languages can have one file for each, such as `mkdocs.de.yml` or `zensical.fr.yml`.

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

## JavaScript: a chain of two calls prints as in Prettier's second run

With the source:

```text
res.status(401).json({ message: "The session has expired, sign in again", code: "SESSION_EXPIRED" });
```

Prettier 3.10.3 breaks the chain on its first run:

```text
res
  .status(401)
  .json({
    message: "The session has expired, sign in again",
    code: "SESSION_EXPIRED",
  });
```

The object now starts with a line break, so a second run of Prettier joins the chain again. `rasp fmt` formats until the result stops changing, so one run writes that last result:

```text
res.status(401).json({
  message: "The session has expired, sign in again",
  code: "SESSION_EXPIRED",
});
```

## JavaScript: a comment never ends up inside another comment

With the source:

```text
interface Props {
  zone? // first
  : string; /**
   * second
   */
  tooltip: string;
}
```

Prettier 3.10.3 prints the first comment into the second one:

```text
interface Props {
  zone?: string; /** // first
   * second
   */
  tooltip: string;
}
```

Two `//` comments on both sides of a `;` or a `,` end up on one line in the same way. rasp starts the second comment on a line of its own:

```text
interface Props {
  zone?: string; // first
  /**
   * second
   */
  tooltip: string;
}
```

Two line comments around the end of a statement stay two comments as well. With the source:

```text
do {} // one
while (a); // two
```

Prettier 3.10.3 prints `do {} while (a); // one // two`, where the second comment is text of the first. `rasp fmt` prints the second one on the next line:

```text
do {} while (a); // one
// two
```

## JavaScript and TypeScript: a comment does not leave its method or its `import()`

With the source:

```text
x = {
  load
  // from the cache
  () {},
};
type A = import(
  "a"
  // the local copy
).B;
```

On its first run, Prettier 3.10.3 moves the comment of a method without statements behind the method, where it reads as a comment on what follows. The second comment lands between the `.` and the name, and the next run moves it back:

```text
x = {
  load() {},
  // from the cache
};
type A = import("a").// the local copy
B;
```

rasp keeps the first one in the body of its method and the second one inside the parentheses:

```text
x = {
  load() {
    // from the cache
  },
};
type A = import(
  "a"
  // the local copy
).B;
```

## JavaScript and TypeScript: comments in front of a body keep their order

With the source:

```text
function load() // prettier-ignore
/* cached */ { read ( ) }
```

Prettier 3.10.3 puts the second comment in front of the first one:

```text
function load() /* cached */ {
  // prettier-ignore
  read ( );
}
```

rasp moves both into the body, in the order they were written:

```text
function load() {
  // prettier-ignore
  /* cached */ read ( );
}
```

## TypeScript: in a Biome project, a union that breaks has one type on each line

Biome 2.6.12 writes a union that fits below its name on one line:

```text
type Kind =
  "none" | "any" | "null" | "bool" | "integer" | "double" | "string" | "date" | "time";
```

The newest formatter crates that Biome has published are 0.7.3, and rasp uses those. They write one type on each line, as Prettier 3.10.3 does.

## TypeScript: a comment does not split a class member

With the source:

```text
class A {
  static /* one
two */ readonly b = 1;
}
```

Prettier 3.10.3 prints the following. A line break behind `readonly` ends the member, so the class now has a member named `readonly` and a second one that is not static:

```text
class A {
  static readonly /* one
two */ b = 1;
}
```

rasp leaves the comment in front of `readonly`.

## JavaScript and TypeScript: a file stays as it is when a comment would change the code

rasp counts the statements and members again when a comment of several lines could move to where a line break ends one of them. If the count differs, it reports the comment and does not write the file. The same goes for a Markdown code block and for a script of a Vue, Svelte, Astro or HTML file.

## JavaScript and TypeScript: a comment in front of a lone semicolon keeps its line

Prettier 3.10.3 drops the lone semicolon in `/* next step */;` together with the line break, and prints `/* next step */ const a = 1;`. rasp drops only the semicolon, so the comment stays on its own line, as it does without one.

## JavaScript: a `#__PURE__` comment stays with its value

With the source:

```text
const a = {
  b: /* #__PURE__ */
    c(),
};
```

Prettier 3.10.3 moves the comment in front of the key. Bundlers then no longer see that they can drop the call:

```text
const a = {
  /* #__PURE__ */
  b: c(),
};
```

rasp keeps it in front of the value, and `#__NO_SIDE_EFFECTS__` too:

```text
const a = {
  b: /* #__PURE__ */ c(),
};
```

## TypeScript: a `?` in place of a type is a syntax error

Only documentation comments may name a type `?`, and TypeScript refuses it everywhere else. Prettier 3.10.3 formats `type P = {title:?,items:{}}` as `type P = { title: ?; items: {} };`, which it cannot read again. rasp reports ``Expected a type but found `?` `` with the place and leaves the file as it is.

## TypeScript: comments on both sides of the `]` of a mapped type stay there

With the source:

```text
type A = {
  [
    K in U // one
  ]: // two
  string;
};
```

Prettier 3.10.3 moves the second comment into the brackets, on its next run out of them again, and so on with every run:

```text
type A = {
  [
    K in U // one
    // two
  ]: string;
};
```

rasp prints the source as it is.

## JavaScript: `lint --fix` keeps a regex test on a value that may not be a string

oxlint 1.98.0 rewrites `/^touch/.test(event.type)` (`unicorn/prefer-string-starts-ends-with`). The regex returns `false` for `undefined`, `null` and numbers, and `startsWith` throws an error for them:

```js
/^touch/.test(event.type);

// oxlint --fix
event.type.startsWith("touch");
```

rasp reports the finding and leaves the code as it is, unless the value is a string or a template literal. The ESLint plugin does not fix such a value on its own either.

## Lint: an unknown output format ends with exit code 2

oxlint 1.98.0 answers `--format nope` with ``Error: couldn't parse `nope`: 'nope' is not a known format`` and exit code 1, the code that also stands for findings. `rasp lint` runs several linters and knows the formats of all of them, so it checks the name before any linter runs. It lists the formats it has and ends with exit code 2, its code for a usage error, whichever files the project holds.

## JavaScript: `lint --fix` leaves out repairs that change what the code does

`oxlint --fix` 1.98.0 also applies the repairs below. rasp reports the same findings and leaves the code as it is:

| Rule                                    | Code                                  | What the repair of oxlint does                                                                                                                           |
| --------------------------------------- | ------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `unicorn/no-useless-spread`             | `[...x.slice(1)]`                     | `x.slice(1)`, which may be a string, a typed array or an iterator. rasp removes the copy where the value is always a new array, such as `Object.keys(x)` |
| `unicorn/no-useless-spread`             | `f(...[], x)`                         | `f(, x)`, a syntax error                                                                                                                                 |
| `unicorn/no-useless-spread`             | `return[...Object.keys(x)]`           | `returnObject.keys(x)`. rasp writes `return Object.keys(x)`                                                                                              |
| `unicorn/no-unnecessary-await`          | `await 0;`                            | `0;`, so the code after it runs too early. `await await x` is repaired                                                                                   |
| `unicorn/require-module-specifiers`     | `const a = 1; export {};`             | removes the `export {}` that makes the file a module                                                                                                     |
| `unicorn/prefer-class-fields`           | `declare a: number;`                  | gives the field a value, a syntax error                                                                                                                  |
| `unicorn/prefer-class-fields`           | `bar; #bar;` and `this.#bar = a`      | gives the value to the field `bar`                                                                                                                       |
| `unicorn/prefer-string-raw`             | `with { type: 'a\\b' }`               | writes a template, a syntax error                                                                                                                        |
| `eslint/no-var`                         | `for (var i = 1 in x)`                | writes `let`, a syntax error                                                                                                                             |
| `unicorn/text-encoding-identifier-case` | `charset === 'utf-8'`, `<p>UTF-8</p>` | `'utf8'`, and `<p>Uutf88</p>`. rasp repairs the encoding of `readFile`, `readFileSync`, `TextDecoder`, `<meta>` and `<form>`                             |
| `unicorn/prefer-query-selector`         | `getElementById('a.b')`               | `querySelector('#a.b')`, another element                                                                                                                 |
| `unicorn/prefer-at`                     | `a.charAt(a.length - 1)`              | `a.at(-1)`, `undefined` for an empty text                                                                                                                |
| `unicorn/prefer-at`                     | `new a[a.length - 1]()`               | `new a.at(-1)()`, a TypeError                                                                                                                            |
| `unicorn/prefer-single-call`            | `router.push(a); router.push(b);`     | `router.push(a, b);`. rasp joins the calls on a variable that starts as an array                                                                         |
| `unicorn/prefer-dom-node-dataset`       | `x.getAttribute('data-a')`            | `x.dataset.a`, `undefined` in place of `null`                                                                                                            |
| `unicorn/prefer-dom-node-dataset`       | `x.setAttribute('data-a-1', b)`       | `x.dataset.a1`, another attribute. rasp writes `x.dataset["a-1"]`                                                                                        |
| `unicorn/prefer-dom-node-text-content`  | `x.innerText`                         | `x.textContent`, which has the hidden text as well                                                                                                       |
| `vitest/prefer-expect-resolves`         | `expect(await x, 'reason')`           | drops the reason                                                                                                                                         |

A repair that would delete a comment together with code is left out as well. Two repairs get the parentheses that oxlint forgets: `[...await x].length` becomes `(await x).length`, and `await Promise.all([a ? b : c])` becomes `await (a ? b : c)`. `unicorn/prefer-at` does not report `x[x.length - 1]! += 1`, which `at` cannot write to.

## JavaScript and TypeScript: where the rules from Biome say less or repair less

The rules `biome/...` are those of Biome 2.6.4. In the cases below Biome reports code that is right, or its fix breaks the code. rasp leaves out the finding or the fix. The rows about CommonJS hold for a `.js` file of a package without `type`, which Biome reads as a module; with `"type": "commonjs"` both agree.

| Rule                              | Code                                                                | What Biome does                                             | What rasp does                                         |
| --------------------------------- | ------------------------------------------------------------------- | ----------------------------------------------------------- | ------------------------------------------------------ |
| `no-redundant-use-strict`         | `"use strict"` in a CommonJS `.js` file                             | removes it, and the file runs in sloppy mode                | no finding                                             |
| `no-global-dirname-filename`      | `__dirname` in a CommonJS file                                      | writes `import.meta.dirname`, a syntax error there          | no finding                                             |
| `no-process-global`               | `process` in a CommonJS file, or beside `typeof process`            | writes an `import`                                          | the finding, no fix                                    |
| `no-process-global`               | `process` in TypeScript                                             | writes a default import, an error without `esModuleInterop` | a fix where the file has a default import from `node:` |
| `no-this-in-static`               | `static open(this: Door)`                                           | reports a `this` that has a type of its own                 | no finding                                             |
| `no-this-in-static`               | `super.open()` in a static method                                   | writes `Parent.open()`, which loses the receiver            | the finding, no fix                                    |
| `use-arrow-function`              | a function that is called with `new` or has a `prototype`           | writes an arrow function, which `new` cannot call           | no finding                                             |
| `use-arrow-function`              | a function that stands in for a class or a module in a test         | the same                                                    | the finding, no fix                                    |
| `no-component-hook-factories`     | a constructor inside another function                               | calls it a component                                        | no finding                                             |
| `no-flat-map-identity`            | `flatMap(async (x) => x)`, `flatMap(({ a }) => ({ a }))`            | writes `flat()`, which gives something else                 | no finding                                             |
| `no-useless-continue`             | `continue` in `finally`                                             | removes it, and an exception then leaves the loop           | no finding                                             |
| `use-strict-mode`                 | a file with `with`, `0644`, `"\7"` or `delete x`                    | adds `"use strict"`, and the file no longer parses          | the finding, no fix                                    |
| `use-single-js-doc-asterisk`      | a list with `*` in a doc comment, or a line without an asterisk     | removes the bullet, or the first letter of the line         | no finding                                             |
| `no-svg-without-title`            | `<svg><title>Shop</title></svg>`                                    | does not see the title                                      | no finding                                             |
| `use-static-response-methods`     | `new Response(null, { status: 302, headers: { Location: "..." } })` | writes `Response.json`                                      | writes `Response.redirect`                             |
| `use-react-async-server-function` | `function count(): number`                                          | adds `async`, a type error                                  | the finding, no fix                                    |

A fix that would delete a comment is left out as well, for every one of these rules.

## JavaScript: a function of your own called `fit` is no test

`noFocusedTests` and `noSkippedTests` of Biome 2.6.4 go by the name alone. They report `fit()` after `const fit = () => resize()`, and the suggested fix calls `it()`, which does not exist there. `biome/no-focused-tests` and `biome/no-skipped-tests` leave a function alone that the file defines itself. An imported `fit` or `xtest` is reported, but gets a fix only where the file has `it` or `test` too.

## JavaScript: an added import stands below the comments about the whole file

For a test file that starts with `/** @jest-environment jsdom */`, the fix of `jest/prefer-importing-jest-globals` in oxlint 1.98.0 writes the import above the comment. Jest reads that comment only at the start of a file, so the tests then run in Node. Above `// @ts-nocheck` the import turns the type check back on. rasp writes the import of `prefer-importing-jest-globals` and `prefer-importing-vitest-globals` below such comments, below a license, and behind a byte order mark.

## TypeScript: an import gets the extension of the file that it leads to

`./helpers.core.js` leads to `helpers.core.ts`. For this import `useImportExtensions` of Biome 2.6.4 suggests `./helpers.core.js.ts`, a file that does not exist. `biome/use-import-extensions` suggests `./helpers.core.ts`. It offers no fix when the new path would lead to another file than the old one.

## JavaScript: a method that strings have as well is not read as one of an array

`slice` and `concat` exist on strings and on arrays, and oxlint 1.98.0 reads every one of them as the method of an array. In the line below, `unicorn/no-useless-spread` calls the spread useless, although it takes the string apart into its characters:

```ts
export const count = (text: string) =>
  [...text.slice(0, 2)].filter((c) => c === "a").length;
```

`unicorn/prefer-spread` even repairs `text.slice()` to `[...text]`, an array in place of a string. rasp looks at the type that is written in the same file, or at the value a variable starts with, and these rules stay silent when it is or may be a string:

- `unicorn/no-useless-spread` and `unicorn/prefer-spread`, which do the same for typed arrays, buffers, blobs and iterators
- `unicorn/prefer-set-has`
- `react-perf/jsx-no-new-array-as-prop`

A value whose type is not written in the file is reported as before.

## JavaScript: rules of `jsPlugins` do not run

The npm package of oxlint 1.98.0 runs the ESLint plugins that `jsPlugins` names. rasp runs every built-in rule, names the rules of `jsPlugins` that it left out in a warning, and exits as if they had found nothing. It reports no unused disable comment then and does not change `oxlint-suppressions.json`, because either may belong to a rule that did not run. A rule of a plugin that is neither built in nor in `jsPlugins` is an error, as in the npm package.

## JavaScript: a template of `htm` keeps the case of its attributes

Prettier 3.10.3 reads every `` html`...` `` as HTML, where the case of a name does not count, and writes `tabIndex` as `tabindex`. rasp does the same. The library `htm` makes elements of React or Preact from such a template, and there the names are properties: React focuses `<input autoFocus />` and not `<input autofocus />`. In a file that loads `htm`, such as `import { html } from "htm/preact"` or `require("htm")`, rasp keeps the names of tags and attributes as written.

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

## PHP: a file mago would break is left as it is

mago 1.66.3 can print PHP that no longer parses. With the source below, where `<?php` is indented with a tab, it moves the heredoc and mixes tabs with spaces in front of the closing `EOF`:

```php
<?php
function a() {
?>
<p>
	<?php
	$b = <<<EOF
one
EOF;
}
```

`mago fmt` writes a file that PHP rejects with "Invalid indentation - tabs and spaces cannot be mixed". rasp parses mago's output again, reports the file as failed and does not change it.

It also compares the code before and after: names, values, strings, operators, their order and how they nest, and the words of the comments. Only what a formatter may change can differ, such as white space, redundant parentheses, trailing commas, the order of `use` lines, or quotes around the same text. When anything else differs, rasp reports the file as failed and does not change it.

## PHP: Windows line endings inside a string are not changed

mago 1.66.3 writes Unix line endings, also inside a heredoc or a double-quoted string with a variable, where the line ending is part of the value. A file with Windows line endings and such a string of several lines would then print other bytes. rasp names the file, asks to convert it to Unix line endings first, and does not change it. Files with Windows line endings that have no such string are formatted as mago formats them.

## PHP: no comma after the last argument of `exit` and `die` before PHP 8.4

When the argument of `exit()` or `die()` does not fit on a line, mago 1.66.3 adds a comma after it. PHP accepts that comma since 8.4, where `exit` became a function; before that, the file no longer parses:

```php
// mago fmt
die(
    'a long message'
        . $reason,
);
```

rasp leaves the comma out when the project's PHP version is older than 8.4.

## PHP: code that mago reads in another order than PHP is left as it is

mago 1.66.3 reads some code in another order than PHP. `$a instanceof $b instanceof $c` becomes `$a instanceof ($b instanceof $c)`, which PHP refuses at run time, and `(1.5)->a()` or `(eval($code))->a()` loses the parentheses that PHP needs. rasp reports such a file as failed and does not change it.

It also reads the variable in `"Zeile $Ωl"` as text, because the name starts with a letter that is not ASCII, and writes `'Zeile $Ωl'`, which prints another text. rasp reports such a file as failed too. `"Zeile {$Ωl}"` is formatted.

## PHP: only the parts of a mago config that rasp uses are checked

mago 1.66.3 refuses to run when `mago.toml` has a wrong key anywhere. rasp reads the parts that decide its answer, so a wrong key in `[linter]` or `[analyzer]` does not stop `rasp fmt`, and one in `[analyzer]` or `[guard]` does not stop `rasp lint`.

## PHP: a file mago cannot finish is left as it is

mago 1.66.3 copies some arguments of a call several times, so about twenty calls inside each other need gigabytes of memory, and an expression with many thousands of operators makes it run out of stack. `mago fmt` then ends, and the files it had not written yet stay unformatted. rasp formats PHP in a copy of its own process, with 256 MiB of stack for each file and the [`[limits]`](https://rasp.pulkit.page/docs/configuration/#limits) for time and memory. When that copy ends early, rasp names the file it was working on, leaves it as it is, formats the rest and exits with 2. `rasp lint` checks PHP in such a copy too: a file that ends it is named, the others keep their findings, and the run exits with 2.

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

When the project has no mago config, rasp gives mago the oldest version that `require.php` in the nearest `composer.json` allows, and PHP 7.4 when nothing names a version. `rasp lint` passes the version of `composer.json` too, so it does not ask for functions that PHP version does not have. mago's finding that code uses syntax of a newer PHP is a warning there and not an error, because libraries often keep such code in a file that only a newer PHP loads. An attribute that stands alone on its line is left out for PHP 7, which reads it as a comment. mago indents the end of a heredoc whatever the version is, which PHP 7.2 and older refuse, and so does rasp. With a mago config in the project or `MAGO_PHP_VERSION`, rasp prints what mago prints. A mago config in your home folder sets the layout, but not the PHP version of a project, so that everyone gets the same result.

## Java: a doc comment that never settles stays as written

google-java-format 2.0.0 adds one more `<p>` on every run to a doc comment that has a paragraph before a `<pre>` inside `{@code}`. rasp leaves the doc comments of such a file as they are and formats the rest.

With the source:

```java
/**
 * {@code
 * a
 *
 * b
 * <pre>c</pre>
 * }
 */
class A {   int x;}
```

google-java-format prints this on its third run, and a longer comment on the next one:

```java
/**
 * {@code a
 *
 * <p><p><p>b <pre>c</pre> }
 */
class A {
  int x;
}
```

rasp prints:

```java
/**
 * {@code
 * a
 *
 * b
 * <pre>c</pre>
 * }
 */
class A {
  int x;
}
```

A file whose long strings never settle keeps those strings as they are in the same way.

## HTML: pages with FreeMarker or Velocity code stay as written

FreeMarker and Velocity are the template languages of many Java projects, often in files that end in `.html`. Prettier 3.10.3 reads their code as text, joins the lines and removes repeated spaces, also inside strings. In Velocity, `##` starts a comment that ends with the line, so a directive that moves behind it does not run any more. Prettier rejects most pages with FreeMarker blocks. rasp leaves an HTML page or an HTML code block in Markdown with such code as it is, and names a page it leaves in a warning. `rasp fmt --check` reports such a page as not checked and fails; list it in `.prettierignore` to skip it. A directive counts at the start of a line. Elsewhere it counts when its argument starts with a `$`, or with a quote and no letter stands before the `#`, or when the page also holds a `##` or an `#end`. It does not count inside a comment, unless that is a conditional comment, inside `{{ }}`, or in the text of `<pre>`, `<textarea>` and any `<script>` that is not `text/html`.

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

## Kotlin: an import stays below its comment

ktlint 2.0.0 sorts the imports although a comment stands right above the first one, and the comment then describes another import. rasp leaves the order when sorting would put a different import next to a comment, and `rasp lint` reports the imports as not sorted. With an empty line below the comment, rasp sorts them as ktlint does.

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

In Oracle, rasp reports a missing blank line after `WITH` and never adds it.
SQL*Plus ends a statement at a blank line unless `SQLBLANKLINES` is on, so the
query would run without its `WITH`.

## A crash of sqruff costs one file

sqruff 0.44.0 ends with a panic on some settings, for example on this one in
`pyproject.toml`:

```toml
[tool.sqlfluff.core]
large_file_skip_byte_limit = 3000000000
```

sqruff then stops, and no other file is checked. rasp runs sqruff in a process
of its own, shared by all SQL files of a run. When that process ends early, rasp
checks each file that was open in it again, in a process for that file alone. So
only the file that is the cause is named with the reason and stays as it was, and
all other files are formatted, linted and fixed. `rasp fmt`, `rasp fmt --check`,
`rasp lint` and `rasp lint --fix` end with exit code 2, also with `--exit-zero`,
which is only about findings. The same holds for a file
that takes longer or needs more memory than `[limits]` allows. A config that
makes sqruff panic costs the files of its folder and of the folders below it.
When no such process can start, for example because of a limit on processes, the
SQL files are named with that reason and the run ends with exit code 2.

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
- a backslash, if the dialect is ANSI, Athena or Redshift,
- a statement or a client command that only the second reading below can read
  (at most 1 MiB, and for most files a few hundred kilobytes), or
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
`LT05` still reports a `SET` statement that is too long, without a fix.

## SQL: a file that ansi cannot read gets another dialect

sqruff 0.44.0 reads every file as `ansi` when no config names a dialect, so it
cannot parse most migrations of Postgres, MySQL and SQL Server projects. rasp
does the same first, and a file that `ansi` can read gives the findings and the
formatting of `ansi`. For any other file rasp goes through the settings of the
migration tool, the files of a Postgres extension, the name of the file and its
folders, the SQL itself, the SQL files around it and the database drivers of the
project. It takes the first reading that succeeds, in this order:

1. The first four dialects that these signs name.
2. The second reading that the next section describes, in the same dialects, and
   as `ansi` unless a setting or a name shows the dialect.
3. The statement that failed in the close relatives of these dialects, such as
   `mariadb` for `mysql`, and in the common dialects, except `tsql`. The common
   dialects are left out when a setting, a name or a driver shows the database,
   because a broken file of a Postgres project would pass as another dialect. With
   drivers of several databases, rasp tries only those. It takes the first that can
   read the whole file. When there is no sign at all, this step comes before the
   second. `sparksql` comes before `clickhouse`, which reads
   most queries of Spark and for which rasp leaves out `CP03` and `CP05`. A query
   with a function of ClickHouse, such as `toDate`, has a sign and is read as
   `clickhouse`. `FINAL`, `GLOBAL IN` and `GLOBAL JOIN` are no sign, since queries
   and tables are often named `final`.

For a file in the migrations folder of Prisma, the `out` folder of Drizzle or
directly in a folder that `sqlc.yaml` lists, rasp tries only the dialect of that setting and its close
relatives, so a file in the wrong dialect still fails. It prints what it chose and
why. A file that none of them can read keeps its findings as `ansi` and is named
as one that could not be checked. The dialect of a `.sqruff` or `.sqlfluff` file
and of an inline `-- sqlfluff:dialect:` line is used as it is. Without one, rasp
also uses the `dialect` under `[sqlfluff]` in `setup.cfg`, `tox.ini` and
`pep8.ini`, which sqlfluff reads and sqruff does not. `dialect` in `rasp.toml` wins
over these three.

When rasp chose the dialect itself, it differs from sqruff in these places:

- `RF01` is left out for `oracle`, because sqruff does not find the table of
  `SELECT t.a FROM t` there and reports the correct reference. It still runs
  when `rules` in the config of sqruff names `RF01`, `references.from` or the
  group `references`.
- `CP03` and `CP05` are left out for `clickhouse` in the same way. The names of
  its types, functions and engines have one valid case, such as `UInt64`,
  `toDate` and `MergeTree`, and these rules ask for another. They still run where
  only the parser points to `clickhouse`, because such a file can be of another
  database.
- `AM02` is left out for `sqlite` in the same way. It asks for `UNION DISTINCT`,
  which SQLite cannot read.
- A string with `\'` in it, such as `'say \'hi\' now'`, ends at another place in
  dialects without backslash escapes. When both readings of the file are possible,
  rasp does not choose a dialect, because a wrong one would change the string. The
  file fails and is named.
- `postgres`, `redshift`, `duckdb`, `greenplum` and `materialize` read `"a""b"`,
  one name with a quote in it, as two names, and `mysql` does so with ``` `a``b` ```. rasp does not choose them for such
  a file. When the dialect is set, rasp reads such a name as one, so that `AL02` does
  not put `AS` into it.
- `tsql` reads almost any words as the call of a procedure. rasp does not choose
  it for a file that calls a procedure without `EXEC`, or that holds `[]`, which
  `tsql` reads as a name.
- Where nothing but the parser points to a dialect, rasp takes one only when each
  statement that `ansi` cannot read holds keywords that databases add to standard
  SQL, such as `DROP CONSTRAINT`, `AS IDENTITY`, `QUALIFY` or `REGEXP`. Those inside
  a statement that starts with `SET` or `BEGIN` do not count.
  `clickhouse`, `duckdb`, `mysql`, `oracle` and `snowflake` read many typos as valid
  SQL, so a mistake such as `VALUES (2 'bob')` would pass. For the same reason rasp
  takes no such dialect for a file with one of these:
  - two statements without a `;` or `/` between them
  - a name such as `delete` or `select`, which is the start of a statement whose `;`
    is missing
  - a comma before `)`, `,` or `;`, or a number beside another value without a comma
  - a comment with `//`, which divides in `duckdb`, or a command with `\`
  - an Oracle command such as `start x` whose file has no `.` and no `/`
- `rasp lint --fix` only moves text and changes the case of keywords, literals,
  known types and well-known functions. Every other rule reports, and does not
  fix: with a wrong guess, `tags [i]` would become `tags AS [i]`, and `UNION` in
  SQLite would become `UNION DISTINCT`, which SQLite cannot read. The same holds
  for a file that `ansi` can read when a setting, a name, the SQL or a driver shows
  a database, because `ansi` turns `SELECT TOP 5 a` into `SELECT TOP 5 AS a`, and
  `SELECT a NOTNULL FROM t` of Postgres into `SELECT a AS NOTNULL FROM t`, which is
  another query. A type in mixed case, such as `String`, and `UUID` keep their case,
  because ClickHouse knows them in that case alone. Such a type, and a function that
  is not well known, such as `multiIf`, also keep their case when no dialect is set
  and nothing shows one.
- `ansi` and MySQL read `#` as the start of a comment. In Postgres `#>`, `#>>`, `#-` and
  `#` are operators, in T-SQL `#t` is a table, and in Oracle `serial#` is a name. As
  `ansi`, sqruff neither checks nor formats the rest of such a line. Without a set
  dialect, rasp lets the project decide what a `#` is. No reading may take
  `#>> '{a}'` or `#> ARRAY['a']` inside a statement for a comment. For any other
  `#>` or `#-` where the project and the SQL do not agree or nothing decides, and
  both Postgres and MySQL can read the file, the file is named as one that could not
  be checked, and it is not changed. The same holds for each `#` inside a statement
  where a setting or a name shows a database without such comments, which is any but
  MySQL, MariaDB, Doris, StarRocks, BigQuery, Snowflake and ClickHouse, and where its
  grammar cannot read the `#`. sqruff cannot read the operator `#` of Postgres, so
  `SELECT a # b` is such a case. Clear signs of MySQL in the file, or drivers of MySQL
  alone, let `#` start a comment whatever the name of the folder is.
- Where the SQL or the project points to Postgres, no fix changes the order of the
  text in a file with a `#` outside its strings and its other comments.
- `CP02` and, for functions that are not well-known ones such as `COUNT`, `CP03`
  report names and do not fix them, because in some databases `Orders` and
  `orders` are two names.

In some dialects, such as `bigquery`, a few statements need a keyword that
sqruff never defined, and sqruff ends there with a crash. rasp defines the
missing keywords, so `CREATE TRIGGER x BEFORE INSERT ON t` is read.

## SQL: the parameters of sqlc are read

sqlc writes the parameters of its queries as `@name`, which is no Postgres, so
sqruff 0.44.0 cannot parse the query unless a config sets its `placeholder`
templater. When `sqlc.yaml` gives a file the engine `postgresql` and no config sets
a templater, rasp reads `@name` as a parameter and keeps it as it is.

## SQL: statements that the parser of sqruff misses

sqruff 0.44.0 cannot parse some valid statements, so it checks nothing around
them. rasp adds the common forms of these to its grammar:

- Postgres: `SAVEPOINT`, `RELEASE`, `ROLLBACK TO`, `ALTER TYPE ... SET (...)`,
  `SET STATISTICS -1`, `ADD GENERATED ... AS IDENTITY` without options, a `NOT NULL`
  table constraint, `FROM ONLY`, `OFFSET` before `LIMIT` and with `ROWS`, event triggers,
  access methods, operator classes and families, `ALTER OPERATOR`, `DROP OPERATOR`,
  `COMMENT ON OPERATOR`, rules, settings of an extension such as
  `SET hnsw.ef_search = 1`, and the operators `<~>` and `<%>` of pgvector.
- MySQL and MariaDB: `LOCK TABLES`, `UNLOCK TABLES`, `ALTER USER`, `SHOW`, `DESCRIBE`,
  `GRANT ... ON *.*` and `a.*`, `?` as a parameter, `MATCH ... AGAINST`, `CASE` and
  `DECLARE a, b` in a procedure, and a function whose body is `RETURN`.
- MySQL and MariaDB: the delimiters `//` and `$$`. At the end of a line they end a
  statement, also without a `DELIMITER` line. A space before one of them is not reported.
- SQLite: `INDEXED BY`, `NOT INDEXED` and `COLLATE` in an expression.
- SQLite, MySQL, MariaDB, Oracle, Snowflake and BigQuery: a comment ends at its first
  `*/`, as in these databases. sqruff reads `/* db/*.sql */` on to a second `*/`. In
  SQLite it goes on to the end of the file without one and checks none of the SQL in
  between, and in the others it cannot read the file. In MySQL and MariaDB the text of
  `/*!50003 ... */` is code, so a comment inside it does not end it.
- `ansi`: a comment ends at its first `*/` when a second one is missing. Without a set
  dialect this does not hold where a setting, a name or a driver shows a database that nests
  comments, such as Postgres, because there the comment is still open.

## SQL: a file that sqruff cannot parse gets a second reading

One statement that sqruff 0.44.0 cannot parse makes it give up on the rest of the
file. rasp then reads it once more, with two additions, in the dialect that is set
or else in the dialects and the order of the section above. A file that sqruff can
parse never gets this second reading, so its findings and its formatting stay
those of sqruff.

- Grammar rules for statements that the dialects of sqruff lack, for `ansi`,
  `duckdb`, `mysql`, `mariadb`, `oracle`, `postgres`, `redshift`, `sparksql`,
  `databricks`, `sqlite` and `tsql`. For example `CREATE NONCLUSTERED INDEX`,
  `GRANT ALL ON db.* TO u`, `CREATE OPERATOR` or `INSERT ... ON CONFLICT` with
  two targets. In this reading a T-SQL procedure can be called without `EXEC`
  only at the start of a batch, and every Postgres statement needs its `;`.
- Lines that belong to a shell and not to SQL are left out: `\connect` and other
  commands of `psql`, `.timeout` and other commands of `sqlite3`, `DELIMITER` of
  `mysql`, `:setvar` of `sqlcmd`, and `SET`, `PROMPT` or a lone `/` of
  SQL*Plus. rasp keeps them byte for byte and the lines of findings stay right.
  A command that rasp does not know, or one with SQL behind `\\`, is not left out.
  Nor is a line of SQL*Plus with a word such as `SELECT` or `FROM`, or with a
  bracket, outside its quotes, or a line of a PL/SQL block before its `/`.

In a script with a `DELIMITER` other than `;` the second reading does two more
things. For the delimiters `//` and `$$` the first reading does them too. sqruff takes `BEGIN` for a statement of its own and accepts a routine
without its `END`, so rasp matches the blocks itself. When they do not match, or
when a routine is in a `/*!50003 ... */` comment that sqruff would skip, the file
counts as unread and the message gives the line. sqruff also has no indentation for these blocks and
would move every line of them to the left. Inside such a routine rasp therefore
leaves out `LT02`, and reports the other rules that move lines without fixing them.

When all of this fails, the file is no template and no setting, name or driver
points to a dialect, rasp tries the second reading in those of `postgres`,
`sparksql` and `duckdb` that the syntax of another SQL file shows, in a folder above it or directly below one
of those, inside the project. Without such a file, or when
a driver in some part of the project names its database, it tries none of them:
the grammars of sqruff also read broken SQL, so that a forgotten comma would pass
in a dialect that the project does not use.

sqruff checks a fix by parsing the changed statement again. In the second reading
rasp makes that check with the added rules, so such a statement is formatted too.
The loop that applies the fixes, `src/tools/sql/engine.rs`, follows that of
sqruff 0.44.0 (<https://github.com/quarylabs/sqruff>, Apache License 2.0).

A file that cannot be parsed even with the stand-ins of the next section is
named, and `rasp lint` exits with code 1 even when nothing else is wrong. When it
holds a tag such as `{{ ref('x') }}`, `<#if a>` or `{TABLE}`, the message says
that it looks like a template, with the line of the tag.

## SQL: templates that no reading knows

One template tag makes sqruff 0.44.0 give up on the whole file. When the second
reading above fails too, rasp reads the file a last time, in the same dialects
and with the same additions, and shows sqruff something of the same width in
place of each tag and client command. That happens only when the config has no
templater but `raw`, and when the plain text cannot be parsed or a string holds a
template with the same quotes, such as `'{{ a('b') }}'`. The tags are `{{ a }}`,
`{% if a %}`, `${a}`, `$(a)`, `$a$`, `%s`, `%(a)s` and `{a}`. In the dialects that
`psql` runs they are also its variables, `:a`, `:'a'` and `:"a"`, and `@a@`, which
Postgres fills in when it runs the script of an extension.

Those parts keep every byte. A fix that would change one, or move one away from
its neighbours, is left out, and so is a rule that would do so. The warning
`sqruff/unread` names the first tag. sqruff cannot know every name in such a
file, so only the LT and CP rules and CV01, CV02, CV04, CV05, CV09, CV10 and CV11
run there, and the warning lists them. AL02, AL09, CV03 and ST08 read one column at a
time, so rasp still reports them, without a fix, for each column that holds no such
part. When a template part before the column can hold the `FROM` of the select, as in
`SELECT a {{ from }}, t b`, the column may be a table, and rasp leaves it alone. A
part right behind an operator, as in `SELECT a + {{ b }}, c d`, is read as a value,
so a table behind it is taken for a column when the part also holds `FROM`. The
warning also names a client command that holds
SQL, as `EXEC` of SQL*Plus does. Template blocks such as `{% if a %}` add no
indent of their own: LT02 asks for the SQL inside them to start where it would
without them.

A mistake is still an error: no other text is skipped, and a file that cannot be
parsed after this is reported with the line that is left. Templates that hold no
complete SQL, such as FreeMarker files and queries without `;` between them,
stay unread.

## SQL: a name that the query does define is not reported

sqruff 0.44.0 does not look into the brackets of `FROM (a JOIN b ON a.x = b.x)`,
the form in which `pg_dump` writes every view, and reports each `a.x` and `b.x`
with `RF01`. It does the same for `NEW` and `OLD` in the body of a trigger. rasp
leaves out these findings. As `ansi`, sqruff reads the table of
`SELECT a FROM ONLY t;` as an alias that nothing uses, and its fix removes the
table. rasp neither reports nor removes it. As `sqlite`, sqruff reads
`ORDER BY coalesce(a, b)` as the name of a column, and rasp leaves out that `RF01`.
The columns inside the call are still checked.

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
line, and the run ends with exit code 2. The case of a word may change only
where a capitalisation rule fixed that very word: `extract(DAY FROM a)` is no
excuse for a changed column `day` on the same line. A `GO` line, the prefix of a
string such as `N'a'` and `:new` or `:old` in a trigger mean the same in any
case, so their case is not compared. With `rasp fmt --range` a
word may change its case only where formatting the whole file changes it. `rasp
fmt`, with and without `--check`, `rasp lint` and `rasp lint --fix` also end with
exit code 2 for a file that could not be parsed. sqruff also turns all line
breaks of a file with Windows line endings into `\n`, those inside strings too;
rasp changes only the parts that a rule fixed.

## SQL: comments and hints stay where they are

sqruff 0.44.0 moves a comment at the end of a line that is too long above that
line, and `DISTINCT` in front of a comment that follows `SELECT`. In BigQuery
this can put `#legacySQL` in front of a query, where it chooses another
language. rasp leaves the comment behind its word, so `LT05` and `LT10` still
report the line. Only a comma or an operator may move past a comment, as `LT03`
and `LT04` do. A hint such as `/*+ BROADCAST(t) */` keeps every byte, also in
Spark and Databricks, where sqruff changes its spaces and its case. `LT05`
reports a line that a hint makes too long, without a fix.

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
  and `AM05` leave it alone. This matters most without a `dialect`. Nor is the
  function in `FROM t, LATERAL f(a)`, which several dialects of sqruff read so.
- `AM02` adds `DISTINCT` to `UNION` only where the dialect is set and knows it,
  because SQLite and SQL Server cannot read `UNION DISTINCT`, and `AM05`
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
- In the other dialects that do not fold case, a part of a date comes first in its
  call, but sqruff reads `day` as one anywhere in the call and whatever the number
  of arguments. So `DATEADD(DAY, 1, day)` becomes `DATEADD(DAY, 1, DAY)` in
  ClickHouse, which does not find the column. `MONTH(day)` in T-SQL becomes
  `MONTH(DAY)`, which a database with a case-sensitive collation does not find, and
  `date_add(day, 1)` in Databricks becomes `date_add(DAY, 1)`, which names the
  result differently. rasp changes the case of the first word only, and only in a
  call with at least three arguments, or two for `DATEPART`, `DATENAME`,
  `DATETRUNC` and `DATE_PART`. The part of a date in `EXTRACT(day FROM a)` follows the setting.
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
- `CV06` and `ST12` leave MySQL files with a `DELIMITER` command alone. `CV06` puts
  no `;` beside a client command such as `GO`, `\gset` or `\G`, nor beside code in
  a comment of MySQL such as `/*!50503 SET a = 1 */;`, which ends with its own `;`.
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
it. rasp judges all other lines as if the missing line break were there. A line
break that only shows then, such as the one before `END` in `ELSE NULL END`, is
reported as well.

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

## Ruby: files in hidden folders are checked

For a folder, `rubocop` leaves out hidden folders such as `test/.excludes` unless a pattern in `AllCops/Include` names them. It checks a file there when the file is named. rasp gives the same result for `lint .` and for a named file, so it checks these files in both cases: a pattern in `AllCops/Include` also covers files and folders whose names start with a dot. `AllCops/Exclude` and a narrower `AllCops/Include` still apply.

## Ruby: the empty line that ends a `<<""` string is not reported

`Layout/ClosingHeredocIndentation` of RuboCop leaves out strings that start with a plain `<<`, but misses the form `<<""`. It then asks to indent the empty line that ends the string, and with that change the string never ends. rasp leaves this form out as well.

## Ruby: `lint --fix` leaves out corrections that change the program

Some corrections that RuboCop 1.93.0 calls safe delete code or change what it does. rasp reports these findings and leaves the code as written, with its built-in cops and with an installed RuboCop alike.

The specification below loses its assertion, and the settings file for Compass, which reads the local variables, loses its settings:

```ruby
result.should == 2
css_dir = "public/stylesheets"

# rubocop --autocorrect
result.should
"public/stylesheets"
```

- Outside the Layout department, rasp applies no correction of a cop with `AutoCorrect: contextual`, such as `Lint/Void`, `Lint/UselessAssignment` or `Lint/UselessAccessModifier`. RuboCop itself holds these back in editors. The last one removes a whole line, and so empties the file `class A; private; X = 1; end`.
- `Style/EvalWithLocation` replaces the file name and the line that the code passes to `eval`. `Style/FormatString` turns `'%s %s' % %w[a b]` into a call with the variables `a` and `b`. `Lint/RedundantSplatExpansion` turns `1, *[2, 3]` into `1, [2, 3]`. `Style/ParallelAssignment` assigns the whole list to `a` in `(a,), b = [1, 2], 3`. `Lint/LiteralInInterpolation` turns `"#{[__FILE__]}"` into the text `[__FILE__]`. rasp applies none of these.
- `Style/NilComparison` and `Style/NonNilCheck` turn `result.should == nil` into `result.should.nil?`, which checks nothing. rasp keeps a comparison after `should`, `should_not` and `be`.
- `Style/RedundantRegexpEscape` turns `/[^#\{b}]/` into `/[^#{b}]/`, where `#{` starts an interpolation. rasp keeps that backslash.
- `Lint/TopLevelReturnWithArgument` turns `return abort("no input")` into `return`, so the script ends without its message and with exit status 0. rasp applies it only when the argument is a value that runs nothing.
- `Style/GuardClause` turns `if value = cache[:a]` with `return value` into `return value if value = cache[:a]`, where `value` is not defined yet. `Style/EmptyLiteral` turns `puts Hash.new.size` into `puts {}.size`, where `{}` is a block, and `String.new`, which holds bytes, into a text. `Style/ExplicitBlockArgument` passes a block on to `instance_exec`, which runs it with another `self`. `Style/MultipleComparison` calls the method in `gets.chomp == "a" || gets.chomp == "b"` once. The built-in cops keep this code.
- `Style/RedundantRegexpArgument` turns `split(/\ /)` into `split(' ')`, which splits at any white space. `Style/RedundantRegexpEscape` turns `/[&\&]/` into the set operator `&&`, and `Style/RedundantRegexpCharacterClass` turns `/(a)\1[1]/` into the group number `\11`. The built-in cops keep this code too.
- `Style/PerlBackrefs` turns `$'` into `Regexp.last_match.post_match`, which raises an error when nothing matched, and `Style/RedundantCondition` turns `list.shift ? list.shift : 0` into one call of `shift`. The built-in cops keep both.
- Many corrections of rubocop-performance 1.27.0 change what a program does. rasp applies one only where the code around it shows that the result stays the same, provided that methods with the names of Ruby's own methods do what those do. Otherwise it reports the finding and keeps the code:
  - `Performance/StringReplacement`: `tr` and `delete` raise an error for text with invalid bytes, `gsub` with a string does not. `Performance/SortReverse` and `Performance/CompareWithBlock`: elements that compare as equal change places, the method in the block can be a protected one, and `max` does not run the block for a single element. `Performance/ConstantRegexp`: with `/o`, a constant that a test replaces keeps its old value. `Performance/RedundantMerge` and `Performance/IoReadlines`: the code can read the object in between. rasp never applies these.
  - `Performance/RegexpMatch`: rasp applies it to a comparison with a regular expression that is written in place, since `match?` raises an error where `=~` gives `nil` for a constant or a variable without a value. For a target below Ruby 3.2 it keeps `value =~ /a/`, which every object accepts there. It also keeps `/a/ === value`, `value =~ /#{pattern}/`, whose parts would run in another order, and every match in a method that reads `$1` or `$~`. `Performance/Squeeze`, `Performance/RedundantSplitRegexpArgument`, `Performance/DeletePrefix` and `Performance/DeleteSuffix` stay in such a method too.
  - `Performance/RedundantSplitRegexpArgument` for `split(/\ /)`, for a regular expression with the option `x` or a `"`, and for one with an escape such as `\e`, `\x20` or `\#\{`.
  - `Performance/RedundantStringChars` for `chars.slice(1)`, which becomes an array, and for an index or range other than a number or a range from 0.
  - `Performance/Caller` for an entry that may not exist, such as `caller[5]`, and `Performance/BigDecimalWithNumericArgument` for a number with a precision or more than 15 digits and for digits after a 0, such as `BigDecimal("010")`, which becomes the octal number 8.
  - `Performance/StringIdentifierArgument` for `send` and `method` of another object, such as `socket.send("ping", 0)`, where the text may be data.
  - `Performance/RedundantBlockCall` and `Performance/BlockGivenWithExplicitBlock` where a parameter, a pattern or a named group has the name of the block. The first also below a `rescue`, the second also where the result of `block_given?` is not a condition.
  - `Performance/ReverseEach` where the result of `each` is used, for example as the last line of a method, or where the list has another name that can change it. `reverse.each` after a call such as `map` or `keys` is corrected.
  - `flatten!` of `Performance/FlatMap` and `gsub!` of `Performance/Squeeze` where the result is used, and `map` with `break` in its block.
  - `Performance/DoubleStartEndWith` for a receiver that is a call, such as `io.gets`, and `Performance/RedundantMatch` for `value.match(/a/)`, which raises an error without a value, and for a pattern with named groups, which would assign local variables.
- A correction of any cop that would delete a comment is left out as well, in `rasp fmt` too, unless the finding is about the comment itself. RuboCop loses the comment in `a do # note` with the block parameters on the next line (`Layout/MultilineBlockLayout`), and in `! # note` with the operand on the next line (`Layout/SpaceAfterNot`).
- Corrections of rubocop-rspec 3.11.0, rubocop-minitest 0.41.0 and rubocop-sorbet 0.17.2 can change what a test checks or what a program does. rasp reports these findings and keeps the code. It never applies the corrections of these cops:
  - `RSpec/ExpectActual` and `Minitest/LiteralAsActualArgument` swap the two sides of a comparison, but `IPAddr.new("1.2.3.4") == "1.2.3.4"` is true and the reverse is false.
  - `RSpec/ChangeByZero`: a value that goes from `1` to `1.0` changes by 0, but it does change. `RSpec/BeEmpty`: `be_empty` also passes for an empty text, `match_array([])` does not. `RSpec/RedundantPredicateMatcher`: `not_to be_start_with("a")` fails for `nil`, `not_to start_with("a")` passes.
  - `RSpec/IteratedExpectation` evaluates the matcher once for all elements. `RSpec/Yield`: `and_yield` evaluates its arguments when the stub is made and refuses a block with another number of parameters.
  - `RSpec/SharedExamples` and `Minitest/TestMethodName` change a name that another file may use.
  - `RSpec/ScatteredSetup`, `RSpec/ScatteredLet`, `RSpec/HooksBeforeExamples` and `RSpec/LetBeforeExamples`, also with `AutoCorrect: always`, `RSpec/LeadingSubject` and `RSpec/MultipleSubjects`: hooks and definitions would run in another order or replace each other.
  - `RSpec/ReturnFromStub`: every call would get the same object, and RSpec refuses `and_return` after `not_to`. `RSpec/SortMetadata` runs the values in another order. `RSpec/ImplicitSubject`: `subject` can be a local variable.
  - `Minitest/LifecycleHooksOrder`: a call such as `focus` in front of a test would apply to `setup`.
  - `Minitest/GlobalExpectations` wraps a value that may be wrapped already, as in `result = _(5)`, and then compares the wrapper. In a method of another class `_` does not exist.
  - `Minitest/AssertInDelta` and `Minitest/RefuteInDelta` compare with a tolerance of 0.001, so `assert_equal 0.0005, rate` would also pass for 0. `Minitest/AssertEmptyLiteral`: `assert_equal [], list` fails for `{}`, `assert_empty` passes.
  - `Minitest/AssertMatch` runs the two sides in another order and does not set `$1`. `Minitest/RefuteMatch`: `refute value.match?(/a/)` raises an error for `nil`, `refute_match` passes. `Minitest/ReturnInTestMethod` turns a passed test into a skipped one.
  - `Sorbet/SelectByIsA`: `grep` finds nothing in a hash. `Sorbet/BindingConstantWithoutTypeAlias` turns the constant into another object. `Sorbet/ObsoleteStrictMemoization` and `Sorbet/ForbidSigWithoutRuntime` add checks when the program runs. `Sorbet/VoidCheckedTests` changes the value that the method returns. `Sorbet/BuggyObsoleteStrictMemoization` starts to keep a value that was computed again before. `Sorbet/ForbidTTypeAlias` removes a constant that a `sig` in this or another file may name.
- rasp applies the corrections of these cops only where the result stays the same:
  - `RSpec/RedundantAround` for a hook in a group that runs its example and nothing else. `RSpec/EmptyHook`, with `AutoCorrect: always`, for every hook but `around`, which would not run the example. `RSpec/SingleArgumentMessageChain` for a plain name without a dot and a call without a block. `RSpec/ReceiveNever` for a stub without a count or another answer, such as `once` or `and_raise`.
  - `RSpec/MetadataStyle` for names that occur once. `RSpec/ImplicitExpect` for an expectation that stands directly in an example, since `should` can be a method of another block. `RSpec/DuplicatedMetadata` for a tag that is repeated at the end of the arguments, but not for `describe :slow, :slow` or `it 'x', :a, name, :a`, where the first one belongs to the description.
  - `Minitest/AssertEqual` where one side is a literal, since `assert_equal nil, nil` fails in Minitest 6. `Minitest/AssertPredicate` and `Minitest/RefutePredicate` for common methods of Ruby, such as `empty?`, since newer versions of Minitest ask the object with `respond_to?` first. `Minitest/AssertEmpty`, `Minitest/AssertIncludes` and their opposites for a call with a receiver, but not for `member?`, since a class can have it without `include?`.
  - `Minitest/AssertInstanceOf`, `Minitest/AssertKindOf` and their opposites for variables and constants, since the two sides change places. `Minitest/AssertOperator` and `Minitest/RefuteOperator` for all operators but `=~`, `!~` and `===`, which can set `$1`. `assert a == b` is only reported while `Minitest/AssertEqual` is on, since `assert_operator a, :==, b` would be reported again. `Minitest/AssertPathExists` and `Minitest/RefutePathExists` for `::File`, since `File` can be a class of the project.
  - `RSpec/SubjectDeclaration` for the name `subject` in `let` and `subject`, but not for names that `RSpec: Language` adds: `let_it_be(:subject)` would become `subject_it_be`. `RSpec/Dialect` for calls with arguments or a block, since a word such as `context` can be a `let`.
  - `RSpec/DescribedClass` where `described_class` is the same constant: not below a group such as `context Bar`, in a pattern such as `in Foo`, or in a group that calls `stub_const`. `RSpec/ExpectChange` for `change { User.count }`, but not for `change { user.name }`, since `change(user, :name)` asks for `user` once.
  - `RSpec/PredicateMatcher` for all predicates but those whose matcher is another one in RSpec, such as `within?` and `truthy?`. `RSpec/ReceiveMessages` for stubs that directly follow each other. `RSpec/EmptyExampleGroup`, with `AutoCorrect: always`, for a group without a body.
  - `Sorbet/EnforceSignatures` writes `sig { returns(T.untyped) }` above an `attr_accessor`, which sorbet-runtime wants without parameters. It adds no signature to a definition with `if` or `unless` after it, to `method_added`, or where sorbet-runtime refuses the parameters, as in `def a(b = 1, c)`.
  - `Sorbet/ForbidTStruct` calls the `factory:` in the parameter list, since `@a = a.call` fails for a caller that passes the value. It leaves a struct with properties below `private`, or with a `default:` that calls a method, as it is.
  - `Sorbet/BlockMethodDefinition` in blocks that are the body of a class, such as `Class.new do`, `included do` and `describe do`. Elsewhere `define_method` does not exist.
- `crates/rasp-ruby/PARITY.md` lists the corrections of these plugins that delete code or break it whatever the values are.
- `Style/BisectedAttrAccessor` removes the whole line of an `attr_writer`, with a comment or other code on it, and leaves a `sig` above it without a method, so the file no longer loads. rasp reports such a pair and leaves it.
- `Standard/BlockSingleLineBraces` writes a block with `do` and `end` on one line with braces. A block with its own `rescue` or `ensure` cannot have braces, so the result of standard-custom 1.0.2 does not parse. rasp reports such a block and leaves it.
- RuboCop reads some heredocs in another way than Ruby does. For a target below Ruby 3.3 it ends `<<A` at an indented `A`, and it takes the marker `' B'` for `B`. `fmt` and `lint --fix` read a heredoc like Ruby, and keep the text of one that two versions of Ruby read differently, such as a `<<~` with white space in an empty line that is wider than the rest. An installed RuboCop leaves alone a file with a heredoc that it misreads. `rasp lint` still reports what RuboCop reports.
- A comment such as `# encoding: iso-8859-1` that becomes active because an empty line above it would go away leaves the file as it is. The line ends after `__END__` stay as they are, since the program can read them.
- RuboCop merges the corrections of all cops in one pass, also where two of them change the same text in the same way. `Style/UnlessElse` and `Style/NegatedIfElseCondition` then turn `unless !ready` with an `else` into `if ready` with the branches exchanged, so the wrong one runs. Outside the Layout department, rasp applies only one of two cops that change the same text. The other one works on the result in the next pass.
- `Style/EvenOdd` turns `x % 2 == 0` into `x.even?`, which raises an error for `2.0`. rasp only reports it. `Style/OrAssignment` turns `x = 5 unless x` into `x ||= 5`, which has another value when `x` is set. rasp keeps it where the value is used, such as at the end of a method.
- `Style/SoleNestedConditional` joins conditions without parentheses, so `if a` around `if b ? c : d` becomes `if a && b ? c : d`. rasp writes `if a && (b ? c : d)`, also for `and`, `in`, a range, an assignment, `=~` with a regular expression on the left, and a condition that ends in `defined? b` or `!b? c`. `Style/OneLineConditional` gets the same parentheses.
- `Style/RedundantParentheses` turns `-((1).succ)` into `-1.succ`, and together with `Style/OperatorMethodCall` it turns `2 * (x.+(1))` into `2 * x + 1`. rasp keeps the parentheses of a number after a sign and writes `2 * x.+(1)`.
- `Style/ConditionalAssignment` with `assign_inside_condition` only moves an assignment that is a statement of its own, and only into branches that bind tighter than the assignment. RuboCop turns `x = if a` with the branch `b and c` into `x = b and c`, and `a && t << (b ? c : d)` into a condition that runs without `a`.
- A correction that moves code past other code can change which names are local variables. After `unless a; name = 1; else; puts name; end`, RuboCop writes `puts name` first, where `name` is a method call. The cops that exchange branches, or write a modifier instead of a block or the other way round, leave such code as it is. So does `Style/ConditionalAssignment`.
- `Style/EmptyCaseCondition` turns `when 1..2` into `if 1..2`, which is not a range any more. rasp leaves ranges and regular expressions in such a `case` as they are.
- `Style/RedundantParentheses` judges each pair of parentheses alone and removes all of them together, so `(a && (b && defined? c)) && d` becomes `a && b && defined? c && d`. rasp keeps the inner pair until the outer one is gone. It also applies `Style/RedundantParentheses`, `Style/RedundantBegin`, `Style/TernaryParentheses` and `Layout/SpaceInsideParens` one after the other.
- `Style/RedundantCondition` turns `b ? a = b : a = c` into `b || a = c`. rasp writes `a = b || c`.
- `Layout/SingleLineBlockChain` does not move a call into the text of a heredoc that opens on the same line.
- No correction deletes a comment, unless the finding is about the comment itself. `Style/IfInsideElse`, for example, deletes a comment after the inner `end`. Outside the Layout department, no correction takes the text of a heredoc away from its opening. Corrections that would put code or a comment into the text of a heredoc, as `Style/GuardClause` does with the other branch of `return <<~TEXT`, or that would exchange or indent it, are left out as well.
- `Style/IfWithSemicolon` turns `unless a; b else if c then d else e end end` into an `if a` that runs `b`. rasp exchanges the branches as well. `Style/UnlessElse` and `Style/NegatedIfElseCondition` can join a branch with the text in front of it. `unless a?` with `else c` and a second line becomes `if a? c`, which calls `a?` with `c`, and `unless a;b;else c end` becomes `if a; c elseb;end`. rasp corrects an `if` on one line with a space in front of the first branch, and one on several lines when the `else` branch starts on its own line.
- When the corrections of a run would turn a file with valid syntax into one with a syntax error, rasp leaves out all corrections of each cop that breaks the syntax by itself. When the rest still breaks it, rasp applies none.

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

## HTML: an event handler with an HTML comment stays as written

A browser reads `<!--` anywhere in the code of an attribute such as `onclick` as the start of a comment, and `-->` at the start of a line too. The code printed on one line would hide what follows, so rasp leaves the value of such an attribute as it is and formats the rest of the page. `i --> 0` inside a line is a subtraction and is formatted.

## HTML: a reference to a line break at the start of a `<pre>` or `<textarea>` stays alone

Prettier writes a line break after the tag of a `<textarea>` or a `<pre>` that starts with `&#10;`. The browser drops the first line break only, so the value would grow by one. rasp writes none.

## HTML: an end tag that is left out stays left out

HTML allows a page without the end tags of `<li>`, `<p>`, `<td>`, `<body>` and some others:

```html
<ul>
  <li>One
  <li>Two
</ul>
```

Prettier 3.10.3 writes the missing `</li>`. rasp only changes the white space and leaves the page as it is here. In Svelte files, where the end tags are part of the syntax, rasp adds them as prettier-plugin-svelte does.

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

A space between two elements in an expression, as in `{ok && (<Card /> <Card />)}`, stays a space when the line is too long. The plugin puts the elements in a `<>` of their own and writes `{" "}` between them. rasp adds no fragment, and without one Astro accepts no `{" "}` there.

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

## Astro: an exported statement stays in one piece before Astro 7

The compiler of Astro 2 to 6 ends an `export` in the front matter at a line break outside of brackets, and behind a closing `}` or `]` of several lines. prettier-plugin-astro 1.1.2 wraps such a statement when it is too long. The page then no longer builds. When Astro 7 is not in use, rasp leaves a statement as written that the compiler reads to its end, but would cut after the change. "Astro: the project decides which line breaks are spaces" says how rasp finds that out.

With `"astro": "^5.0.0"` and the source:

```text
---
export type Size = "small" | "medium" | "large" | "extra-large" | "extra-extra-large" | "extra-huge";
---
```

prettier-plugin-astro prints:

```astro
---
export type Size =
  | "small"
  | "medium"
  | "large"
  | "extra-large"
  | "extra-extra-large"
  | "extra-huge";
---
```

`astro build` then stops with `Unexpected "|"`. rasp keeps the line.

The same compiler can also read too far. After an arrow function it waits for a `{` or for a list on several lines. When `[⏎ () => import("./a.astro") ⏎]` is joined into one line, the statement after it, such as `const { title } = Astro.props`, moves out of the function of the page too, and the page loses its props. rasp leaves such a statement as written as well. `export function`, `export interface`, objects and most lists and calls are formatted as usual. Checked with `@astrojs/compiler` 2.10.3, 2.13.1, 3.0.1 and 4.0.0, which Astro 4, 5 and 6 use.

## Astro: brackets an older compiler needs

The compiler of Astro 6 and older (`@astrojs/compiler`) misreads some markup in `{}` that has no brackets around it, and prettier-plugin-astro 1.1.2 removes them. In a project that uses `html` or `none`, rasp keeps them in three places.

| Page                                   | Prettier                         | What the compiler makes of Prettier's                                 |
| -------------------------------------- | -------------------------------- | --------------------------------------------------------------------- |
| `{ok && (<b>x</b> <i>y</i>)}`          | `{ok && <><b>x</b> <i>y</i></>}` | a fragment that drops the space between its two elements              |
| `{(<>x</>)}` and `{ <>x</> }`          | `{<>x</>}`                       | `(void 0)` followed by a template, which stops the page with an error |
| `<table>…{ok && (<tr>…</tr>)}</table>` | `{ok && <tr>…</tr>}`             | a table that takes in all that follows it                             |

A space or line break beside the markup does the same work as the brackets, so `{ <b>x</b><i>y</i> }` gets them too. rasp prints the first two with brackets, and the row on lines of its own:

```text
{ok && (
  <tr>
    <td>2</td>
  </tr>
)}
```

Markup that already sits right against its `{` and `}` stays there. Checked with `@astrojs/compiler` 2.10.3, 2.13.1, 3.0.1 and 4.0.0.

## Astro: white space the compiler of Astro 7 treats its own way

Cases where the layout of prettier-plugin-astro adds or removes a space that visitors see:

- In a component, Astro 7 drops the space of `<Card>{first} {last}</Card>`. When the line is too long, Prettier writes `{" "}` there and the space appears. rasp breaks the line without it. A `{" "}` in the source stays.
- A space between two elements with a `slot` attribute is no content. As `{" "}` it would be, and the component would no longer show the fallback of its default slot. rasp writes no `{" "}` there.
- A `{" "}` stays an expression where Astro would drop a plain space: in a component after an expression or before one at the start, and in other elements where only comments are between it and a tag, as in `<p>{first}{" "}<!-- note --></p>`.
- Astro takes a `<style>` out of the page and puts a bundled `<script>` elsewhere. When only these are before or after a space, Astro drops the space, and rasp writes no `{" "}` there. In an expression a `<style>` stays where it is, and so does the space beside it.
- A no-break space between two tags of a component counts as white space, so a line break beside it would remove it. rasp leaves such a component as written.

## Astro: a `style` attribute beside `define:vars` stays on one line

When a page has `<style define:vars={{ color }}>`, the compiler of Astro 6 and older copies every `style` attribute into a JavaScript string. Prettier breaks a long `style` over several lines, and the build stops with `Unterminated string literal`. In a project that uses `html` or `none`, rasp leaves the `style` attributes of such a page as written.

## Astro: an end tag holds a name and comments, nothing else

In `<b>Price</b⏎<Icon name="right" />` the end tag has no `>`, so everything up to the next `>` belongs to it. Astro 7 stops the build with an error. Prettier refuses such a page too. rasp does the same for a project with Astro 7. It also refuses a comment that holds a `>`, as in `</p /* a > b */>`, because its parser ends the tag there. Astro 6 and older ignore what stands in an end tag and build the page, so there rasp formats the page and keeps the end tag as written.

## Astro: the end of a fragment an older compiler misses

In the text of a fragment, the compiler of Astro 6 and older reads a quote or a slash as the start of a string that ends with the line. Tags and expressions on the rest of that line become text. In `<>it's</>` it misses the `</>` and puts the rest of the page into the fragment. In a project that uses `html` or `none`, rasp prints the `</>` of such a fragment on a line of its own when there is a space or a line break before it, where Prettier pulls it up. When a tag or an expression comes after the quote, rasp leaves the content of the fragment as written, because other line breaks would turn markup into text or text into markup. The text of a page before its first tag has the same problem when the page has no frontmatter, and rasp leaves such a page as written. A `</>` on the line of such a text there shows as text, and rasp leaves the page as written too. A single word in quotes, such as `"late"`, does no harm.

```text
{
  isLate && (
    <>
      It's late
    </>
  )
}
```

## Vue and Astro: a line comment does not move to the end

Vue puts the code of `{{ }}` in a call without a line break after it, and Astro 6 and older do the same with `{ }`. A line comment at the end of the code takes in the closing bracket, and the page no longer compiles. Parentheses around the code prevent that, and Prettier removes them. rasp leaves an expression as written when a line comment would come last in it and does not in the page.

```vue
<p>
  {{ (total // in cents
  ) }}
</p>
```

## Vue: `}}` in an expression does not end it early

Vue ends the code of `{{ }}` at the first `}}`. When a function is the last thing in a `${ }`, Prettier prints the two brackets next to each other and the page no longer compiles. rasp leaves such an expression as written.

```vue
<p>{{ `${list.map(function (x) { return x.name } )}` + `${function () { return b } }` }}</p>
```

## Astro: a comment beside the name of a tag stays

Astro 7 reads `</* note */ p>` as a paragraph with a comment in its tag. The same goes for `</ /* note */ p>` and `</p /* note */>`. rasp leaves such an element as written. Prettier formats it and moves the name behind the comment, to `< /* note */ p>`.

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

In HTML files, rasp keeps the content of an element as written when its `style` attribute sets `white-space` to `pre`, `pre-wrap`, `pre-line` or `break-spaces`, or `white-space-collapse` to `preserve`, `preserve-breaks` or `preserve-spaces`. When it sets `display` to `inline`, `inline-block`, `inline-flex`, `inline-grid` or `inline-table`, rasp adds no space around an element such as `<div>`, because that space would be visible. Vue, Angular and Astro remove or join such white space when they compile a template, so nothing changes there. Styles from a class or a style sheet are not known, as in Prettier.

## HTML: the edges of an inline element with a `<textarea>` keep their spaces

```html
<p>
  <b>Text<textarea></textarea> </b><i>more</i>
</p>
```

A `<textarea>` stands in the line like a word. Prettier 3.10.3 treats it as a block when it is the first or the last child of an inline element. It drops the space before `</b>` here, and it puts a line break, which the browser shows as a space, between `<b>` and a `<textarea>` with several lines. rasp keeps the space where there is one and adds none.

## HTML: Markdown inside an element stays as written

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

## HTML and Vue: a line break between two Chinese or Japanese characters stays

In Firefox a line break between two Chinese or Japanese characters is not shown, and a space is. Prettier 3.10.3 reads both as the same and prints `は。 彼` when the line has room. rasp keeps a line break there as a line break and a space as a space.

## HTML: server code stays as written

Mako runs the lines that start with `%` and the code in `<%! %>`, and ERB, EJS and ASP run the code in `<% %>`. Prettier 3.10.3 reads both as text, joins the lines and removes repeated spaces, also inside strings. A `% endif` that shares its line with other text, or Python code on one line, does not run any more. rasp formats an HTML page around the `<% %>` tags of ERB, EJS and lodash when each tag is on one line, as in the `public/index.html` of Vue CLI. The text inside a tag stays as written, and rasp keeps the result only when every tag is still in the same place between the same elements and quotes. It leaves every other HTML page with such code as it is: one with a tag over several lines, with code lines of Mako, with a tag beside an element that has no closing tag, or with a tag as a value without quotes. An HTML code block in Markdown with server code stays as written too. `rasp fmt --check` reports such a page as not checked and fails; list it in `.prettierignore` to skip it. Comments and scripts with a template type, such as `text/template`, do not count.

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

## Java: the output is settled in one run

google-java-format 2.0.0 changes its own output when run again on some files. It re-indents the continuation of a long string it split, and it re-wraps some comments and doc comments. rasp repeats the formatting in memory until nothing changes and writes that result, so `rasp fmt` then `rasp fmt --check` passes.

With `style = "aosp"`, a long string argument is first split like this:

```java
        call(
                "the first part of a string that is too long for one line and the rest of it, which"
                    + " goes on",
                1);
```

and the second run of google-java-format, like the first run of rasp, gives:

```java
        call(
                "the first part of a string that is too long for one line and the rest of it, which"
                        + " goes on",
                1);
```

When the result never settles, rasp leaves the doc comments, then the long strings, of that file as they are, and formats the rest.

google-java-format also wraps a comment after an import that is too long for the line, and then refuses its own output, because it does not accept a comment between two imports:

```java
import org.acme.zoo.Reader; // NOPMD this comment goes on past the end of the line and is therefore wrapped by the tool
import org.acme.zoo.Writer;
```

rasp keeps such a comment on its line and formats the rest of the file.

A file can end with a comment after an import, without a line break. rasp ends that line before it sorts another import below it, so the import does not become part of the comment.

## Java: an import that keeps a class of `java.lang` in sight stays

google-java-format removes every import from `java.lang`. Beside a star import of another package that has a class of the same name, the file no longer compiles, because the name is then ambiguous or means the other class:

```java
import java.lang.Module;
import org.acme.inject.*;

class Setup {
  Module module;
}
```

rasp keeps the import of a class of `java.lang` that the file uses when the file also has a star import or a module import from outside `java` and `javax`. Without such an import it is removed, as in google-java-format. A class of the same name in the package of the file itself is not visible to either formatter.

When two equal imports differ in the comment behind them, google-java-format drops the second line with its comment. rasp keeps both.

## Java: findings where Checkstyle or PMD stop

The built-in Java rules report the same rule, line and column as Checkstyle 14.5.0 with its Google style and PMD 7.30.0 with its quickstart rules. Where Checkstyle has two messages of one rule for the same place, rasp has two as well. The text of the Checkstyle findings is rasp's own. rasp differs in these places:

- PMD stops with an error on some files that compile, such as one that writes `Record<K, V>` for a class `Record` of its own package, which PMD takes for `java.lang.Record`, and reports nothing for them. rasp checks them like any other file.
- Checkstyle stops with an exception on a doc comment that holds `{@snippet}` or `<!---->`. rasp goes on.
- Checkstyle also reads `@SuppressWarnings` on the use of a type, as in `new @SuppressWarnings("all") A()`, where Java does not allow it, and then drops every finding up to the end of the file. rasp ignores it.
- With a `checkstyle.xml` of your own, Checkstyle looks for a relative suppression file, header or import control file in the folder it was started in. rasp also looks next to the `checkstyle.xml`. So an optional suppression file that Checkstyle would pass over in silence counts in rasp.
- Checkstyle refuses a whole `checkstyle.xml` when it has a rule, a property or a token that Checkstyle 14.5.0 no longer has, a rule in the wrong place, a file that is missing, or a `${name}` that nothing sets. rasp moves a rule from the wrong place to the right one, leaves out only the other parts, names each of them in a `checkstyle/config` warning, and runs every other rule.

## HTML: pages of October CMS and Winter CMS stay as written

A page, layout, partial or mail template of these systems is a `.htm` file with settings in the INI format, then PHP code and then the markup, with a line of `==` between the parts. Prettier 3.10.3 reads the settings as text and joins their lines, so the page loses its address and its layout. rasp leaves an HTML file as it is when it does not start with `<` and has a line with only `==`, or would get one where a long line breaks. `rasp fmt --check` reports such a page as not checked and fails; list it in `.prettierignore` to skip it.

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
- In SCSS, `@each $item in $list, {` runs once, with the whole list as the item. Without the comma it runs once per item. `@if $flag, {` always holds, because a list with an item is never false, and `@while` and `@return` read the comma the same way.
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

The same goes for a selector. When a line break ends the escape in `.\61` and a space follows before `b`, Prettier prints `.\61 b`, which is one class name. rasp prints two spaces.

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

## Markdown: data between template tags stays as written

A Liquid or Jekyll block can hold YAML that the tag reads, such as the options of a setting. Prettier 3.10.3 reads the lines as text and removes their indentation, so the YAML means something else. rasp keeps everything between `{% name %}` and `{% endname %}` when the first line below the tag is a YAML entry and the lines hold an entry or a block of text below a key, or start with two lower-case keys. In a list item the lines move with the item.

With the source:

```text
{% configuration %}
name:
  description: >
    The name to show.
  required: true
{% endconfiguration %}
```

Prettier prints:

```text
{% configuration %}
name:
description: >
The name to show.
required: true
{% endconfiguration %}
```

rasp keeps the source.

## Markdown: the text between Hugo's `{{< >}}` tags stays as written

Hugo hands the text between `{{< name >}}` and `{{< /name >}}` to the shortcode without reading it as Markdown. It can be code, TOML or a diagram. Prettier 3.10.3 formats it as Markdown: it drops the indentation, turns `*` into `_` and `* one` into `- one`. rasp prints the text as written when the closing tag is on a later line. A tag shown as code is not one, and neither is a pair in two items of a list or two rows of a table. In a list item the text moves with the item. A tag that spans several lines stays as written too, where Prettier prints its end as `> }}`, which Hugo cannot read.

With the source:

```text
{{< code-toggle file=hugo >}}
[params]
  pattern = *a* * b
{{< /code-toggle >}}
```

Prettier prints the following, rasp keeps the source:

```text
{{< code-toggle file=hugo >}}
[params]
pattern = _a_ * b
{{< /code-toggle >}}
```

## Markdown: the end of a container stands below its start

VitePress and Docusaurus read the lines from `::: info` to the next `:::` as a container. A `:::` that is indented to the list above it still ends the container. Prettier 3.10.3 does not know containers and reads that `:::` as text of the list. rasp prints it in the column of the line that starts the container.

With the source:

```text
::: info

- a

  :::
```

Prettier keeps the two spaces. rasp prints:

```text
::: info

- a

:::
```

## Markdown: the body of a MyST directive that is not Markdown stays as written

MyST reads `:::{name}` as a directive up to the next `:::`. The body of `{code-block}`, `{toctree}` or `{math}` is not Markdown. Prettier 3.10.3 formats it as Markdown: code loses its indentation, and `*`, which adds all pages to a `{toctree}`, becomes `-`. rasp formats the body of directives that hold Markdown, such as `{note}` and `{tab-item}`, and prints any other directive as written.

With the source:

```text
:::{code-block} yaml
a:
  b: *c*
:::
```

Prettier prints the following, rasp keeps the source:

```text
:::{code-block} yaml
a:
b: _c_
:::
```

## Markdown: the options of a MyST directive stay on their lines

MyST reads the lines that start with `:` right below `:::{name}`, or a block between two `---` lines there, as the options of the directive. Prettier 3.10.3 takes them for text: with `proseWrap` set to `always` or `never` it joins them, and in every mode it turns `*` in a value into `_`. rasp prints them as written and formats the text below them.

With `proseWrap: always` and the source:

```text
:::{figure} a.png
:alt: a *b*
:width: 3
:::
```

Prettier prints the following, rasp keeps the source:

```text
:::{figure} a.png :alt: a _b_ :width: 3 :::
```

## Markdown: the blocks inside a definition stay there

Hugo, Jekyll, PHP Markdown Extra and Pandoc read `: text` below a term as its definition, and indented blocks below it as a part of it. Prettier 3.10.3 does not know definitions. It moves those blocks to the first column, which takes them out of the definition. rasp prints a definition with indented blocks below it as written. That includes a line with a tag such as `<br>` directly below a list in it.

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
```

## Markdown: attribute lines of kramdown and Python-Markdown stay next to their block

Jekyll, GitHub Pages and MkDocs give a block an id, a class or a table of contents with a line such as `{:toc}` or `{: .wide}` directly above or below it. Hugo and the attribute plugins of markdown-it write it without the colon, such as `{.wide #sizes}` or `{class="wide"}`. Prettier 3.10.3 reads that line as text: it moves it into the list item, quote or table above it, and away from the heading it belongs to. The page then loses its table of contents, classes and ids. rasp keeps such a line as written, on its own line.

With the source:

```text
* TOC
{:toc}

## Install *it*
{: #install}

| a | b |
|---|---|
| 1 | 2 |
{: .wide}
```

Prettier prints:

```text
- TOC
  {:toc}

## Install _it_

{: #install}

| a         | b   |
| --------- | --- |
| 1         | 2   |
| {: .wide} |
```

rasp prints:

```text
- TOC
{:toc}

## Install _it_
{: #install}

| a   | b   |
| --- | --- |
| 1   | 2   |
{: .wide}
```

When indented text follows such a line below a list, rasp prints the list and that text as written, as it does below a template tag, because the text may belong to the last item.

One case is left as Prettier has it: when the next line is a lone `-`, `+` or `*`, or starts with a number and `)` other than `1)`, it only counts as text because the attribute line above it does, so rasp joins both lines.

## Markdown: Python in a code block is formatted

Prettier 3.10.3 has no formatter for Python and leaves a block of ` ```python ` as it is. rasp formats it with the formatter of ruff, with the settings of the project. With `embeddedLanguageFormatting` set to `"off"` rasp leaves these blocks as written too.

## Markdown: Svelte in a code block stays as written

In a project that uses prettier-plugin-svelte, Prettier 3.10.3 also formats the ` ```svelte ` blocks of Markdown files. rasp leaves them as they are.

## Markdown: code keeps the spaces at the end of its lines

Spaces at the end of a line can count in code: a line of context in a diff may hold only a space, and a backslash before a space means something else than one at the end of the line. Prettier 3.10.3 removes them from every code block that it does not format itself. rasp keeps the code as it is, in Markdown and in MDX.

With the source, where `·` stands for a space:

````text
```diff
·a
·
-b·
+b
```
````

Prettier prints the following, rasp keeps the source:

````text
```diff
·a

-b
+b
```
````

## Markdown: a heading keeps the `#` in its text

Only the last run of `#` in a heading is its closing sequence. Everything before it is text. Prettier 3.10.3 prints that text without a closing sequence of its own, so the next reader takes the `#` in the text for one and drops it. rasp prints a closing `#` when the text ends in a `#` after a space, in Markdown and in MDX.

The source, a heading with the text `C #`:

```text
# C # #
```

Prettier prints the following, a heading with the text `C`. rasp keeps the source:

```text
# C #
```

## MDX: a file is never formatted into something MDX reads differently

prettier 3.10.3 reads `.mdx` with an MDX 1 parser, where a blank line ends a JSX block and single-line and multi-line components mean the same. MDX 2 and 3 read both differently, so prettier's output can change the page or stop it from compiling. rasp prints what prettier prints, then reads the source and the result as MDX 3. When they differ, the JSX blocks, imports and exports that cause it stay as written. When that is not enough, the whole file stays as it was, with a note such as `warning: page.mdx is not safe to format: formatting it would change what MDX reads, so it was left unformatted`. `rasp fmt` then exits 0, and `rasp fmt --check` exits 2.

Text on the same line as its component gets no paragraph, text on its own line gets one. The source:

```text
<Trans>Hello <Name/>, you have {count} new messages and {rest} more to read.</Trans>
```

prettier prints the following, which wraps the text in a `<p>`. rasp leaves the block as written:

```text
<Trans>
  Hello <Name />, you have {count} new messages and {rest} more to read.
</Trans>
```

A code block with a blank line, indented inside a component:

````text
<Note>
  ```js
  start()

  stop()
  ```
</Note>
````

prettier prints the following, which moves the end of the code block and starts a second one that never ends. rasp leaves the file as it was:

````text
<Note>
  ```js
  start()

stop()

```
</Note>
```
````

An empty line inside a template. The source:

```text
export const code = `
first   line

    indented
`
```

prettier ends the export at the empty line and prints the rest as Markdown, so the string changes:

```text
export const code = `
first   line

    indented

`
```

rasp reads the export to its end, as MDX 2 and 3 do, and adds only the semicolon. The same holds for an attribute such as ``<CodeBlock code={`...`} />`` and for `{...}` between two paragraphs.

rasp also differs from prettier in these cases:

- Code in braces, such as `{t("a  b")}` or `{a * b * c}`, is code and not prose: it is not wrapped, its spaces stay, and `*` and `_` start no emphasis. prettier prints `{t("a b")}` and `{a _ b _ c}`. When such code runs over several lines, only the indentation of its lines goes, as in prettier, and not when it holds a template, a comment or a string that crosses a line.

- An underscore inside a word, as in `MAX_SIZE and _restart_`, starts no emphasis. prettier prints `MAX*SIZE and \_restart*`.
- A block that a tab indents and that holds a template keeps its tabs, because MDX 2 and 3 take them off the lines of the template. prettier replaces the tabs with spaces, which end up in the string.
- `*` and `_` next to a character outside of the basic plane, such as most emoji, stay as written, because MDX parsers do not agree on what they mean there.
- An explicit `{" "}` between two elements that stand alone is kept. prettier replaces it with a plain space or a line break, which MDX 2 and 3 drop there.
- A `{/* comment */}` over several lines is kept as written. prettier reads it as text, so `*/` becomes `_/` or `\*/` and the file no longer compiles.
- Backslashes in the label of a link definition are printed as written. prettier adds another one on every run.
- A list stays as tight or as loose as MDX 2 and 3 read it, as in a Markdown file. prettier drops a blank line between two items when it holds spaces, and adds one between all items when only a nested item has one, which removes or adds the `<p>` in every item.
- A closing tag below a list moves to the start of its line when its spaces would put it into the last item of the printed list. prettier keeps the spaces, so MDX 2 and 3 look for the opening tag inside that item and stop with an error.
- The printed file is the one a second run leaves alone. prettier needs several runs for some files.
- A file that MDX 3 cannot read, such as one with an unclosed component, is left as it was. The warning names the line, also when formatting would not have changed the file.

The code in both files is compared as a syntax tree: strings, templates, regular expressions, numbers, names and comments must have exactly the same value. Only these differences are allowed, because they do not change what the code does: quotes around the same value, semicolons, trailing commas, parentheses without meaning, quotes around a property name, `{"text"}` and `"text"` as an attribute, spaces between class names in `class` and `className`, line breaks in the text of an element where JSX drops them, and the layout of CSS and GraphQL in `css`, `styled`, `gql` and `graphql` templates. Such a template, and a code block in a language that rasp formats, may differ only when formatting both versions gives the same result.

Checked with remark-mdx 3.1.1.

## Markdown: front matter ends only at a line of its own

A page can start with a `---` line that is a rule, not front matter. Prettier 3.10.3 ends the front matter at the next line that starts with `---`, even when more follows on that line, such as the underline of a heading or the second row of a table. It then cuts that line in two. rasp ends the front matter only at a line that holds nothing but the delimiter, as Jekyll, Hugo and GitHub do. The one exception is the section name of an Internet-Draft, such as `--- abstract`.

With the source:

```text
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

rasp formats none of these files, and no code block in Markdown with one of these names.

## Spelling: `--fix` changes prose, not code

typos 1.53.0 writes every correction that has one choice, wherever the word stands: with `--write-changes` it renames a variable in the one file it reads, changes a key that a program looks up, breaks a link to a heading, and turns correct German, French or Spanish words into English ones.

`rasp spell` reports the same words, but `--fix` only corrects plain words in paragraphs of Markdown and in comments that have their line for themselves, where the line reads as English. Every other finding stays and says why it was not fixed.

## Spelling: encrypted files are left alone

typos 1.53.0 checks every text file, also `config/credentials.yml.enc` of a Rails app. The encrypted text can hold letters that look like a typo, and a corrected letter makes the file unreadable for good. For example, `typos --write-changes` puts an `a` in front of the letters `n` and `d` when they stand alone between two signs, because it reads them as the word `and`.

`rasp spell` and `rasp check` do not read files that end in `.enc`, `.encrypted`, `.gpg`, `.pgp` or `.age`.

## Fixes leave files alone that a program compares byte by byte

Prettier 3.10.3, ruff 0.17.7, oxlint and typos 1.53.0 change every file they are given. When the file is listed in a `SHA256SUMS` file, has a signature beside it, holds SOPS or Ansible Vault values, or is a golden file of a test, one changed blank makes `sha256sum -c`, `gpg --verify`, the decryption or the test fail.

No fixing command of rasp changes such a file. `rasp check` and `rasp spell` still report the problem and say why it was not fixed. `rasp fmt`, `rasp lint --fix` and `rasp deadcode --fix` name the files they left alone.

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

## Markdown: emphasis markers in a formula stay as written

```markdown
The best values are $w_1^*, w_2^*, b^*$.
```

Markdown reads `*, w_2^*` as emphasis here, and Prettier 3.10.3 prints `$w_1^_, w_2^_, b^*$`, which is another formula, or none, for GitHub, MathJax and KaTeX. rasp keeps `*`, `_`, `**` and `__` as they are when one of the two markers is between `$` and `$` or between `$$` and `$$`. As in Pandoc, the first `$` has no space after it, and the last one has no space before it and no digit after it, so `from $5 *to* $6` holds no formula.

In bold text, Prettier also turns `$\mathcal{F}_3$` into `$\mathcal{F}\_3$`, which shows an underscore in place of an index. rasp adds no backslash to a formula.

One case stays as in Prettier: a formula that starts with text behind `$$` and ends with `$$` behind text on a later line. Both read its first line as the start of a math block, so the next line with only `$$` ends that block, and the text of the next formula is formatted as prose. A formula with each `$$` on a line of its own avoids this.

## Markdown: a math block without an end gets none

Prettier 3.10.3 reads a line with only `$$` as the start of a math block that runs to the end of its quote, its list item or the file, and writes a second `$$` there. On GitHub, and wherever `$$` has no meaning, the new line is text on the page. rasp adds no `$$`. A line such as `$$ {#eq-a}` or `$$ (a)` ends the block with a label in Quarto and MyST; Prettier takes it for more of the formula, reads every `$$` after it the wrong way round and puts blank lines into the next formula. rasp ends the block there. When the block is cut off because its next lines lack the `>` or the indent, rasp prints the quote or list and the text directly below it as written.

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

The same goes for a page or template that ends with text and has no line break after it, such as a file that holds only `main/page`: mago adds a line break, which PHP prints, and rasp does not.

## PHP: a constant named `SELF` keeps its name

Every CodeIgniter 3 project has `define('SELF', ...)` in its `index.php`. mago 1.66.3 takes the constant for the keyword and writes `echo SELF;` as `echo self;`, and PHP then stops with "Undefined constant". rasp keeps the name, and that of a constant named `PARENT`. In `SELF::create()`, `new SELF` and `$a instanceof SELF` the word means the class, and rasp prints it in lower case like mago.

## Python: a file that ruff could not read again stays as written

Python refuses a single value with a star after `return`, but ruff 0.17.7 reads it. When the value is too long for the line, ruff puts it in brackets, and then its own parser refuses the file. rasp leaves such a Python file as it is and names the star. A code block in Markdown still gets the layout of ruff.

With the source:

```text
def describe():
    return *"a text that is much too long to fit on a line of eighty-eight characters, whatever comes"
```

ruff prints the following, which `ruff format --no-cache` does not read any more, and rasp keeps the source:

```text
def describe():
    return (
        *"a text that is much too long to fit on a line of eighty-eight characters, whatever comes"
    )
```

The same goes for every other Python file or notebook whose new layout does not parse. Ruff 0.17.7 removes the parentheses of a statement such as this one, but moves the comment behind them to the front, so that the condition ends in the comment. rasp names the file, says that the formatted text would not parse, exits with 2 and changes nothing:

```text
restart() if (  # after a change
    changed
) else wait()
```

## Python: code in a docstring with tabs settles in one run

With `docstring-code-format`, ruff 0.17.7 measures the code in a docstring that is indented with tabs before it turns the tabs into spaces. A line that is then too long is only wrapped by the next `ruff format`. rasp repeats the run for such a file and writes the text that further runs of ruff do not change.

## Python: comments, parentheses and `# fmt: off` settle in one run

`ruff format --no-cache` 0.17.7 changes some of its own output in the next run. That happens with a comment inside an expression, with parentheses behind `await`, around the value in `with (a) as b`, with two parentheses around the value of a `with` or around a string of several lines, with a string of several pieces behind `for a in`, and with `# fmt: off`.

```text
with ((a, b)):
    pass
```

The first run of ruff prints `with (a, b):`, the second prints `with a, b:`. Python reads both as two context managers instead of one tuple, which cannot be one and fails when it runs. rasp repeats the run for a script or a notebook that holds one of these and writes the text that further runs of ruff do not change.

Ruff also prints `with ((a := b),):` as `with (a := b,):`, which turns one context manager into a tuple and breaks code that worked. rasp names such a file, exits with 2 and changes nothing.

Around an empty stretch between `# fmt: off` and `# fmt: on` with code below it, ruff adds two more blank lines in every run and never stops. rasp names such a file as well and changes nothing.

## Python: no dependency findings when the dependencies are dynamic

`dynamic = ["dependencies"]` leaves the list to the build backend, for example
to a Hatch plugin or to `setup.py`. deptry 0.25.1 then sees a project with no
dependencies and reports every import as missing. rasp reads the files that
`[tool.setuptools.dynamic]` names, and in the other cases it prints a warning
and leaves the dependency checks out. Test: `tests/deadcode_deptry.rs`.

deptry also skips notebook cells whose `source` is one string instead of a list
of lines. rasp reads both forms. In a notebook with a `%%bash` cell, `x = !ls` or
`np?`, deptry finds a syntax error and drops every import of the notebook. rasp
leaves out the cells in other languages and reads the rest. It names a notebook
that does not parse and exits 2. Tests: `tests/deadcode_python.rs` and
`tests/deadcode_held_back.rs`.

## Dead code: a fix keeps files that other files name

`knip --fix --allow-remove-files` deletes every file that no import reaches, also when a `Dockerfile`, a `Makefile`, a shell script or a workflow starts it. rasp still reports such a file, but keeps it, says which files it kept, and keeps the exports and dependencies that they use. It never changes a file that `[files] exclude` or `.raspignore` leaves out. While it cannot read a file that could name one, it removes nothing; it does not look into files over 10 MiB. Test: `tests/deadcode_held_back.rs`.

## Python: installed packages are not searched for dead code

vulture 2.16 reads every `.py` file below the folder, also those of a virtualenv
and of `node_modules`. Nobody can remove what is unused there, and a name that a
package uses hides the same name in the project. rasp leaves both out. Test:
`tests/deadcode_python.rs`.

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

Some fixes rasp applies, but not everywhere:

| Rule                                               | Where rasp leaves the code as it is                                                                                         |
| -------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------- |
| `no-self-assignment`                               | when `$a = $a;` is the whole body of an `if` or a loop without braces: without it, the next statement would become the body |
| `no-redundant-readonly`                            | when `readonly` stands alone, as in `__construct(readonly int $x)`: without it, the class loses the property `$x`           |
| `combine-consecutive-issets`, `no-redundant-isset` | when a comment stands between the parts, which the fix would delete                                                         |
| `no-redundant-use`                                 | in a Blade template: mago does not see that `@if ($user instanceof User)` in the page uses the import                       |
| `array-style`, `explicit-nullable-param`           | when the nearest `composer.json` with a PHP allows one that cannot read `[1]` (5.3) or `?A` (7.0), also with a mago config  |
| `explicit-octal`, `readable-literal`               | likewise for `0o755` (PHP 8.0) and `1_000_000` (PHP 7.3)                                                                    |
| `sensitive-parameter`                              | likewise for `#[\SensitiveParameter]` (PHP 7.4)                                                                             |

rasp applies only the fixes on a tested list, so a fix of a new or rarely used rule is also left out.

## CSS: `<!--` and `-->` are not removed

Old pages hide their styles from browsers without CSS:

```html
<style>
  <!--
  a { color: red }
  -->
</style>
```

A browser skips the two marks, but in an XHTML file they are a comment. rasp keeps such a style in a page as it is written, as Prettier 3.10.3 does. A stylesheet, or a Vue, Svelte or Astro file, that holds the marks outside comments and strings is reported and not changed. Prettier refuses `-->` behind a rule too, but formats `<!-- /* text */ -->` in front of one.

## CSS and Less: a value with a plus sign stays a value of its own

In CSS and Less, Prettier 3.10.3 prints a space after the sign of a percentage that follows another value: `background-position: left +50%` becomes `left + 50%`, which is not valid CSS. rasp keeps the source. In SCSS the sign is an addition, and rasp prints `$a + 50%` like Prettier.

## CSS: a dot with a minus behind it stays in a number

No CSS value holds `.-` before a digit outside a string, a `url()` or a comment. For `calc(1.-2px + 3px)`, Prettier 3.10.3 prints `calc(1-2px + 3px)`. rasp keeps the dot and does not break a list for it. Before a letter, as in `1.-x`, it removes the dot like Prettier. In SCSS it prints the value like Prettier, and in Less it reports a syntax error.

## Handlebars: the doctype is kept

Prettier 3.10.3 removes `<!DOCTYPE html>` from a Handlebars template, because the parser of Glimmer has no node for it. A browser then shows the page in quirks mode. rasp keeps the doctype as written and formats the rest as Prettier does.

With the source:

```text
<!DOCTYPE html>
<html   lang="en"></html>
```

Prettier prints:

```text
<html lang="en"></html>
```

rasp prints:

```text
<!DOCTYPE html>
<html lang="en"></html>
```

## Handlebars: an escaped mustache in an HTML comment stays escaped

Handlebars also runs the mustaches inside an HTML comment. In `<!-- \{{name}} -->` the backslash turns that off. Prettier 3.10.3 removes the backslash, and rasp prints the comment as written. rasp also keeps `<!---a-->`, of which Prettier drops the first character.

## Handlebars: a template that would change is refused

After rasp formats a template, it reads the result again and compares it with the source. Prettier 3.10.3 changes the following templates. rasp leaves the file as it was, names it and exits with `2`:

- a `<pre>` or `<textarea>` whose white space would change: Prettier indents the lines of a `<textarea>` and those of an element or a block inside a `<pre>`;
- a `<script>` or `<style>` with mustaches whose code would change: Prettier fills its lines as if they were prose, so `// a` takes in the next line and two statements without a semicolon end up on one line;
- `{{true a}}`, of which Prettier drops the arguments;
- `{{#a.b}}{{else a.c}}{{/a.b}}`, of which Prettier drops the `.c`;
- a `class` with a space that HTML does not know, such as a no-break space between two letters, which Prettier turns into a plain space, so that one class becomes two;
- two backslashes in front of `{{! a comment }}` or a block, of which Prettier drops one, so the tag becomes text;
- `{{^a~}}b{{else}}c{{/a}}`, which Prettier turns around to `{{#a~}}c{{else}}b{{/a}}`, so that the `~` trims the other section;
- a raw block such as `{{{{raw}}}}`, which Prettier prints as `{{#raw}}`, and a declaration such as `<![if a]>`, which it removes with all that follows.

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

rasp also keeps other code that the plugin loses: the key of a renamed value with a default (`{#each list as { a: b = 1 }}`), all parts of `<svelte:element this="{a}{b}">`, the comments in `<svelte:options>`, and a text after `<!-- prettier-ignore -->` that stands before a script. An attribute with a double quote in its value, such as `generics='T extends "a" | "b"'`, keeps its single quotes, as the plugin would print double quotes inside double quotes. The result of an await block that shows nothing stays, such as in `{#await task then value}{/await}`. A block that holds only a space, such as `{#if a} {/if}`, keeps one space where the plugin prints two, and so does the text after a block element. A comment inside a pattern, such as `{#each a as { b /* c */ }}`, or in a `{@debug}` tag stays, where the plugin removes it. With `svelteSortOrder: "none"` a page that holds only a script is formatted, where the plugin prints an empty file. After a nested script or style with `<!-- prettier-ignore -->`, the next element is formatted, which the plugin leaves as written.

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

## CSS, SCSS and Less: no space between `!important` and the semicolon

Prettier 3.10.3 prints `display: none !important ;` as written, and when a line break stands in front of the semicolon, the semicolon gets a line of its own. rasp removes the white space in all three languages, as it does for every other value.

## CSS, SCSS and Less: a selector or a media query that no browser reads is refused

A browser drops the whole rule when its selector or its media query is not valid, as with `a, {`, `.* {` or `@media (max-width: 9px) and only screen {`. Prettier 3.10.3 formats such a rule as if it did something. rasp names the line and leaves the file as it is. Less 1.4 removed selectors such as `(~".span@{index}") {`, and rasp refuses them too.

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

## Less: a lookup in the result of a mixin has no space

Prettier 3.10.3 writes `#lib.rgbify(@accent) []` for `#lib.rgbify(@accent)[]`, and two semicolons behind the call of a mixin in a namespace: `#gradient > .vertical(#fff, #000);;`. Less 4.9.1 gives the same CSS for both. rasp adds neither the space nor the second semicolon.

## Less: the dot of a division stays

In Less 4, `./` divides everywhere and `/` divides only in parentheses. Prettier 3.10.3 takes the dot in `3./2` for the end of a number and drops it, so `.box(3./2)` passes `3/2` instead of `1.5`. rasp keeps the dot.

## Less: a doubled minus stays glued

Less reads `(@a)--1px` as `@a` minus `-1px`, and `(@a) --1px` as a list of two values. Prettier 3.10.3 adds the space after a parenthesis or a call. rasp adds none.

## SCSS: a space after a minus that decides the value stays

Sass 1 divides in `1 / - 2`, which gives `-0.5`, and it reads `1 / -2` as two numbers with a slash between them. Sass 2 reads both as two numbers. Every version reads `- -$a` as a number and `--$a` as a name. Prettier 3.10.3 removes the space after the minus in these cases. rasp keeps it between two numbers written out around a slash, also where parentheses would divide anyway, and between two minus signs. Everywhere else it removes it, as in `- 2deg` and `$a / - 2`.

## Shell: places where shfmt changes what a script does

shfmt 3.15.0 gives some scripts another meaning. rasp prints these as they were meant:

```sh
# the source
eval "echo $`echo name`"
cat << -END

# shfmt: $$ is the number of the process, and <<- is another operator that ends at END
eval "echo $$(echo name)"
cat <<-END

# rasp
eval "echo \$$(echo name)"
cat << -END
```

In a `<<-` text, shfmt also adds tabs to a line that continues the one above it, where they become part of the text. rasp leaves that line as written.

In a script for `sh`, shfmt writes `((i++))` as `( (i++))`, and removes the inner parentheses with `simplify`. Where `sh` is bash, as on Fedora and Arch Linux, the first counts and the second looks for a command named `i++`. rasp keeps `((` and `))` together.

shfmt also removes the carriage return at the end of a line inside of a string or a here-document, which a script needs to speak HTTP:

```sh
printf 'GET / HTTP/1.0\r\n\r\n'
nc example.com 80 <<EOF
GET / HTTP/1.0
EOF
```

The first command keeps its line ends. When the lines of the second one end in a real carriage return, rasp leaves the file as it is and says that the script `holds a carriage return in a string or here-document, which formatting would remove`. A script whose first line ends in a carriage return has Windows line ends, which rasp replaces as shfmt does.

`crates/rasp-shell/PARITY.md` lists every case.

## Shell: a line that a backslash continues loses nothing

shfmt 3.15.0 drops the text after a dollar sign when a backslash ends the line and a digit with more text follows, so this becomes `echo "$"`:

```sh
echo "$\
1t"
```

A shell reads `$1` and then `t`. rasp keeps both.

An end mark can also stand behind such a line:

```sh
cat <<END
text
\
END
echo done
```

bash, dash and zsh join the two lines and end the text there. shfmt takes the rest of the file as text and adds a second `END`, which the shell then runs as a command. rasp says that the end mark `is joined to a line that ends with a backslash` and leaves the file as it is.

## Shell: a script that reads its own lines stays as written

A script can print its own comments as help, or unpack data that follows its `exit`:

```sh
tail -n +4 "$0" | base64 -d >logo.png
exit
# the data starts here
aGVs   bG8=
```

shfmt formats those lines too, or moves them to another line number. A script that only asks for its own name, as in `cd "$(dirname "$0")"`, reads no lines and is formatted like any other. rasp formats a script that reads itself only when the lines it reads stay the same. Otherwise it leaves the file as it is and says that the script `reads its own lines, which formatting would change`.

## Shell: `lint --fix` leaves out fixes that can change the script

ShellCheck 0.12.0 offers fixes for a person to review, and most of them change what a script does. rasp reports these findings, and `lint --fix` leaves the script as it is:

```sh
files="a b"
rm -f $files

# with the fix of SC2086, which removes one file named "a b"
rm -f "$files"
```

`lint --fix` applies two fixes, and only where they keep the meaning:

- `` `date` `` becomes `$(date)` (SC2006). A shell reads the text in `$(...)` together with the script, and the text between backticks when the line runs, so some commands stay as they are: one with a backslash, a `#`, a parenthesis other than in `$(`, `|&`, `<<`, `! !`, a file name of digits before another redirection, or the words `case`, `esac`, `select`, `function`, `coproc` and `time`. Outside of bash the same is true for `[[`, a lone `{` and braces or brackets that do not match, which ksh refuses. A script stays as it is when an alias can come in: one that names `alias`, one for ksh or mksh, and one for another shell than bash that reads a file with `.` or `source`.
- `$name` becomes `${name}` (SC2250) when the project turns that rule on. bash reads `$x{a,b}` as `$xa $xb` and `{$a,$b}c` as `$ac $bc`, so a variable in or before such a list keeps its form. The same is true before a letter outside ASCII, before a continued line and before more text inside of `${1:-...}`.

Neither is applied in these places:

- right after a dollar sign: in `"$` + a continued line + `` `date`" `` the result would start with `$$`, the process number
- in a script with a translated string such as `$"Starting $name"`, because its text is the key of the translation
- in a script that reads its own file, because it can keep a text or an archive there: `$0` or `$BASH_SOURCE` is the whole value of a variable, the file of a `<`, or an argument of a program other than a shell and commands such as `echo`, `dirname` and `test`

A script that prints its own source in another way, for example with `declare -f`, or that opens its file by its plain name, sees the new text.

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

## C and C++: one run gives the settled layout

clang-format 23.1.8 can change its own output when it runs again, for about 1 file in 140 of large open source projects. rasp repeats the formatting until nothing changes and writes that text, which is also what clang-format prints once it settles. Where clang-format switches between two layouts for ever, rasp always takes the same one of the two. In a few files it moves the text of a comment by some spaces on every run and never stops. rasp then writes the text at which only that movement is left.

## C and C++: a comment after a namespace is kept

With `FixNamespaceComments`, clang-format 23.1.8 replaces any comment after the closing brace of a namespace:

```text
} // TODO: remove this once the old API is gone
```

becomes

```text
} // namespace a
```

rasp changes only a comment that says nothing but which namespace ends, such as `// namespace old`. Every other comment stays as written.

## C and C++: the text that a macro quotes stays as written

`#define CHECK(x) check(x, #x)` turns the code between its parentheses into a text that the program can print. clang-format 23.1.8 formats that code, so `CHECK(f(1,2))` prints another text afterwards. rasp keeps the arguments of a macro of the same file that quotes them, and adds no braces around the call of a macro.

## C and C++: code that clang-format would change is left alone

clang-format 23.1.8 can print other code than it read. Outside CUDA files it splits the CUDA operator `<<<`:

```text
int i = a <<< b;
```

becomes

```text
int i = a < < < b;
```

With `SpaceBeforeAssignmentOperators: false` it joins the `&` qualifier of a member function with the `=` after it:

```text
A &operator=(const A &) & = delete;
```

becomes

```text
A &operator=(const A &) &= delete;
```

With `RemoveParentheses`, `QualifierAlignment`, `EnumTrailingComma` and `NumericLiteralCase` it can write code that does not compile, and it can split a file path in a macro:

```text
#define FT_TYPES_H <freetype/fttypes.h> // types
MOCK_METHOD(int, Foo, (int), (override));
```

becomes

```text
#define FT_TYPES_H <freetype / fttypes.h> // types
MOCK_METHOD(int, Foo, int, override);
```

rasp keeps such code as it is. The [parity report](crates/rasp-cfamily/PARITY.md) lists every case.

rasp also compares the tokens, comments and includes before and after. When the code would change, it reports the file and leaves it as it is.

## Markdown: content of a list item below a template tag stays there

Jekyll, Hugo and Go templates replace a line such as `{% if a %}` before anything reads the Markdown, so an indented block below the tag still belongs to the list item above it. Prettier 3.10.3 ends the list at the tag and moves the block to the first column, which takes it out of the item. rasp prints such a list as written, with its tags. When a tag is the last line of a list item and text follows directly below it, Prettier puts a blank line between them, which takes the text out of the item. rasp adds none. Prettier also removes a line that holds only `>` when it stands directly above or below a tag in a quote. Without the tag, the two paragraphs around it become one, so rasp keeps the line.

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

## Markdown: an escaped line break in a title stays escaped

`&#10;` in the title of a link, an image or a definition is a line break that a browser shows in the tooltip.

```text
[a]: /u "one&#10;> two"
[b]: /v
```

Prettier 3.10.3 writes a real line break in its place. Its next run reads the second line as a quote, and both definitions are lost. rasp keeps `&#10;`.

## Java: a file that google-java-format never stops changing stays as written

google-java-format 2.0.0 adds one more `<p>` to some Javadoc comments every time it runs. When its output still changes after 16 runs, rasp leaves the file as it was and names it in a warning.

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

rasp neither formats nor lints a file without a `#!` line that starts with a C comment, or that has a line starting with `#include <`, `#include "`, `#define`, `#ifdef` or `#ifndef` before any line with `<<<`, with `<<` and no `;` at its end, with a quote at its end or with a text such as `src="` or `echo "` that it opens and does not close (lines that start with `#` do not count). A file of the second kind is still checked as a script when it has a here-document or a `# shellcheck` comment, when it has more lines that only a shell script has, such as `fi`, `echo hello`, `name=value`, a `$variable` or a `# comment`, than statements that end in `;` (such a line counts as a script line only when it starts with a command such as `cd`, or holds a `$(`, a backtick, `=$` or a `$variable` and no `=`), or when none of its lines looks like C code.

## Files named `.sh` in another language are left alone

A file can be named `.sh` and start with `#!/usr/bin/perl` or `#!/usr/bin/expect -f`. shfmt 3.15.0 reads it as bash and removes the semicolons of the Perl script:

```perl
#!/usr/bin/perl
my $x = 1;
print $x;
```

rasp does not format a file whose `#!` line runs a program for another language, such as `perl`, `python3`, `node`, `expect`, `tclsh`, `awk`, `csh` or `fish`, and `lint --fix` does not change it. `rasp lint` still reports SC1071 or SC1008 for it, as ShellCheck does.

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

## Terraform: labels, comments and indexes that `terraform fmt` deletes stay

`terraform fmt` 1.17.3 deletes a block label that holds a `%` or a `$`, a comment between two labels, and an index that is only `true`, `false` or `null`. The resource then has another address or the file no longer parses. rasp keeps all of them.

With the source:

```text
resource "x" /* why */ "y" {
  a = b[true]
}
```

`terraform fmt` prints:

```text
resource "x" "y" {
  a = b[]
}
```

rasp prints the source as it is. `crates/rasp-infra/PARITY.md` lists every case.

## Protocol Buffers: comments that `buf format` deletes stay

`buf format` 1.76.0 deletes a comment that stands before a comma it removes. It also needs more than one run for some files, and rasp prints the text it settles on.

With the source:

```text
option (x) = {
  foo: "goo" /* kept */,
  bar: 1
};
```

`buf format` prints:

```text
option (x) = {
  foo: "goo"
  bar: 1
};
```

rasp prints:

```text
option (x) = {
  foo: "goo"
  /* kept */
  bar: 1
};
```

## Terraform: a folder without a tflint configuration uses the one of the project

`tflint --recursive` uses the `.tflint.hcl` of the project folder only for that folder, and `--config` replaces the files in all other folders. With rasp a folder uses its own `.tflint.hcl` or `.tflint.json`, and without one the file of the project folder. `config` under `[lint.terraform]` replaces all of them.

## Terraform: a circle of modules is always an error

tflint follows local modules that call each other until `count` or `for_each` ends the circle. `terraform init` fails on them, so rasp reports the call that closes the circle.

## Protocol Buffers: a broken module does not hide the others

`buf lint` stops at the first module that does not compile and prints only its errors. rasp prints them and lints the other modules of the workspace.

## Protocol Buffers: a deleted file is reported at its old path

`buf breaking` gives no path for a file or a package that was deleted. rasp names the old path of the file, line 1. Files that only a sparse checkout or `.gitignore` leaves out are not deleted. When a file no longer imports a file that buf brings along, such as `google/protobuf/duration.proto`, buf reports that one as deleted too. rasp only counts it in the note about files that were not chosen. `crates/rasp-infra/PARITY.md` lists every difference.

## Markdown: a hard line break beside a template tag stays

Two spaces at the end of a line are a line break on the page. Prettier 3.10.3 reads a line that starts with a `{{ }}` or `{% %}` tag as a block of its own and drops the spaces after it and before it. Jekyll and Hugo fill in the tag before or while they read the Markdown, so the break is lost on their pages. rasp keeps it.

With the source, where the first two lines end with two spaces:

```text
{{ page.author }}
{{ page.date }}
Berlin
```

Prettier prints the lines without the spaces. rasp prints them as they are.

## Dart: a fresh clone keeps the style of its packages

`dart format` 3.14 reads the language version of a package from `.dart_tool/package_config.json`. Without that file, as in a fresh clone, it uses the newest style, and `dart pub get` then changes the style of the same files. rasp takes the version from the SDK constraint in `pubspec.yaml`, which is the version `dart pub get` writes into that file. rasp does the same when the file is damaged or does not list the package, and names a damaged file. If `pubspec.yaml` has no SDK constraint either, rasp reports the damaged file and leaves the Dart files as they are.

When a `package:` include in `analysis_options.yaml` cannot be resolved, `dart format` drops the whole file, so `page_width: 120` has no effect until `dart pub get` has run. rasp keeps the settings in the file and names the missing include once. For the well-known lint packages in `crates/rasp-dart/PARITY.md` it knows the settings without `dart pub get`. The formatter settings of other missing packages apply only after it.

When `analysis_options.yaml` is not valid YAML, `dart format` stops with an exception. rasp names the file and leaves the Dart files as they are.

## Dart: the output does not change in a second run

`dart format` 3.14 changes some of its own output when it runs again. rasp repeats the formatting until nothing changes and writes that result.

## Dart: a comment in a record type does not swallow the next field

In packages with a language version of 3.6 or earlier, `dart format` 3.14 moves code into a comment. With the source:

```dart
(int value, // comment
String label) x;
```

it writes `String label) x;` behind `// comment`, and the code is gone. rasp leaves such a file as it is and reports it.

## Dart: code that takes too long or too much memory stays as written

`dart format` 3.14 can run for minutes on very deeply nested code. rasp stops at the time limit from `[limits]`, or when the search for the best line breaks holds more than 256 MB of memory, leaves the file as it is and reports it. A single call with more than about 5,000 arguments in a package with a language version of 3.6 or earlier can reach that limit too.

## Markdown links: a link from the root of a site is not an error

`[Guide](/guide/)` in the page of a documentation site starts at the root of
that site. lychee 0.24.2 cannot check it without a root folder and counts it as
broken, so a project with a documentation site got thousands of errors for
links that work. rasp leaves these links out until `root_dir` is set under
`[lint.links]` in `rasp.toml`, or in `lychee.toml`, and then reports the ones
whose file is missing. Test:
`links_to_the_root_of_a_site_are_checked_only_when_the_root_is_known` in
`tests/links_parity.rs`.

## Markdown links: headings behind a byte order mark and in a folder count

`[Setup](docs/#setup)` leads to the heading in `docs/README.md`, which GitHub
shows for the folder. lychee 0.24.2 reports it as missing, and it does not find
the first heading of a file that starts with a byte order mark. rasp finds
both. Test:
`links_to_headings_behind_a_byte_order_mark_and_in_a_folder_are_checked` in
`tests/links_parity.rs`.

## Markdown links: more anchors are found

The link checker of rasp does the work of lychee 0.24.2 and finds some anchors
that lychee reports as missing: headings written in HTML inside of Markdown,
`id` attributes in a tag that goes over more than one line, ids in a comment as
in `## Usage {/*usage*/}`, headings directly below a tag in `.mdx` files, the
numbers that GitHub gives to headings with the same text, and headings with a
no-break space or with vowel signs and accents of their own, as in Hindi, which
GitHub names in another way than lychee. A line of a file
shown as text, as in `guide.md?plain=1#L3`, is not an anchor.
With `method = "HEAD"` lychee does not look for the anchor of a web page. rasp asks
such a page with `GET`, because `HEAD` brings no page to look in.
A pattern of `exclude_path` counts when it fits `docs/a.md`, as in `lychee docs`, or
`./docs/a.md`, as in `lychee .`, where it must name the `./` or begin at its `/`, as
`/docs/` does: `^\..*` means hidden files and not all of them.
`[Site](//example.com/a)` is the web address `https://example.com/a`, not a
file, and `guide.md/a` is a missing file. Of a web page that only a script fills,
as in `#/route` or `#!route`, rasp asks the page and not the anchor. Tests: `crates/rasp-links/src/fragments.rs`
and `crates/rasp-links/src/files.rs`.

## Web links: fewer requests, and a host that asks for a pause gets it

rasp sends at most four requests at a time to each host, where lychee 0.24.2
sends up to ten, and starts with `HEAD`. It waits as long as `Retry-After` says, up to a
minute. When a host asks for a longer pause, refuses with 429 again and again or has
cost five minutes of pauses, failed requests and late answers, rasp stops asking
it and warns that its other links were not checked; lychee counts each of them
as broken. The login of `basic_auth` only goes to the scheme and host that its
pattern names, where lychee looks for the pattern anywhere in the address.
Answers with 500, 502, 503 and 504 are
asked for again. A page that leads to an app, as in `some-app://open`, is fine.
rasp speaks HTTP/1.1 and lychee HTTP/2 where it can, so a few servers that keep
programs out answer 403 to one of them and not to the other. lychee counts that
answer as broken, and 999 too; rasp warns that the page was not checked. After a redirect
to another host, headers and passwords of the first one are not sent. An
address in a private network, such as `http://localhost:3000`, is only asked when
a setting names its host; otherwise a warning counts its links, where lychee
asks each of them.
With `include_mail = true`, rasp looks at the form of a mail address and at the mail servers of its domain
and never talks to one of them. Tests: `crates/rasp-links/tests/web.rs`.

## GitHub Actions: `shell: python` steps are checked with the Pyflakes rules of ruff

actionlint 1.7.12 gives these steps to pyflakes when it is installed and skips them otherwise, so its findings depend on the machine. rasp checks them with the Pyflakes rules that `rasp lint` uses for `.py` files. The finding names the rule and the place in the script:

```text
.github/workflows/ci.yml:7:9: error [actionlint/pyflakes] this Python script has a problem: F401:1:8: `os` imported but unused
```

pyflakes has no rule names and other messages, and a few of its messages have no counterpart in ruff. Where the script holds `${{ }}` expressions, which are only known when the workflow runs, rasp reports no syntax errors, and nothing about a name, a text or a value that an expression is part of. When an expression is part of a name in the code, a name that the script defines or imports, or a whole statement, rasp cannot know which names the script defines and uses, so it reports no unused, undefined or repeated names for that script. `# noqa` comments work as in `.py` files. A script longer than 64 KiB or nested more than 1,000 levels deep is named as not checked, and the run fails with exit code 2. A rasp that is built without its `python` feature names every such step that way.

## GitHub Actions: the jobs are checked in the order of the file

actionlint reads the jobs from a Go map, whose order changes from run to run. A broken local action is reported only where it is used first, so its line changes too. rasp takes the jobs in the order of the file.

## GitHub Actions: a workflow that expands without end is reported

YAML anchors can make a small file stand for millions of values. actionlint then runs until the memory is full. rasp stops when the work for one file is far above what its size explains, keeps the findings it has, names the file and fails with exit code 2. No rule setting hides this, and none hides that a workflow is not YAML. YAML nested more than 200 levels deep, expressions nested more than 100 levels deep and JSON text for `fromJSON()` nested more than 200 levels deep are reported and fail the run the same way.

## Dockerfile: a file that stops hadolint is checked

hadolint 2.16.1 ends with an internal error on some valid files, for example `FROM b${A}${B}` below a named stage, and then reports nothing for any file of the run. rasp checks these files.

## Dockerfile: the messages are written for rasp

The rule names, places and levels are those of hadolint 2.16.1, the messages are not. A `RUN` whose commands take too much work to read, for example 30 `$(` inside each other, makes `rasp lint` fail with exit code 2 and name the file, because its commands were not checked. When the scripts of one file, each with an `export` line for every variable of its stage, come to more than 8 MiB, or tens of thousands of stages build on each other, the `RUN` that crosses this limit and every later one are not checked, which fails the run the same way. No rule setting or ignore comment hides this, or that a file cannot be parsed. A script that uses an unknown variable in a stage with more than 500 variables gets no SC2153, the suggestion of a similar name, because shellcheck needs gigabytes for such a list.

## Dockerfile: the value of an option is not taken for a package

```dockerfile
RUN pip install --no-cache-dir --timeout 100 flask==3.1.0
RUN dnf install -y --color never bash-5.2.37 && dnf clean all
```

hadolint 2.16.1 does not know that these options take a value, so it takes `100` and `never` for packages without a version and reports DL3013 and DL3041. rasp takes the options with a value from the help texts of pip 9.0.3 to 26.3.1 and dnf 4.14.0 and 4.24.0, and reports nothing. It also knows the names that pip accepts and leaves out of its help, such as `--default-timeout`. It does not know shortened names such as `--time`. For pip this changes `--all-releases`, `--build-constraint`, `--cache-dir`, `--cert`, `--client-cert`, `--config-settings`, `--download`, `--exists-action`, `--global-option`, `--group`, `--install-option`, `--keyring-provider`, `--log`, `--only-final`, `--refresh-package`, `--report`, `--requirements-from-script`, `--resume-retries`, `--retries`, `--timeout`, `--uploaded-prior-to`, `--use-deprecated`, `--use-feature`, `-C` and `-d`. For dnf it changes `--advisory`, `--bz`, `--color`, `--cve`, `--disableexcludes`, `--excludepkgs`, `--releasever-major`, `--releasever-minor`, `--rpmverbosity`, `--sec-severity` and their other spellings.

When a value is joined to its letter, as in `dnf install -y -d1 bash` or `apt-get install -y -tstable curl`, hadolint takes the package behind it for the value and reports nothing. rasp reports the package without a version. hadolint also reads the letters of such a value as options, so `pip install -t/usr/local/lib flask` has a `-c` for it and `apt-get install -tbullseye curl=1` a `-y`. rasp does not, for apt-get, dnf, gem, microdnf, pip, tar, useradd, wget, yum and zypper. The letters `-C`, `-D`, `-R` and `-r` of zypper mean something else behind the command, so rasp reads what is joined to them like hadolint.

## Dockerfile: `--` ends the options

`pip install -- flask==3.1.0` installs one package with a version. hadolint 2.16.1 takes the `--` for a package without one, and rasp does not. The same is true for the other package managers, except that hadolint reports nothing for `gem install -- a:1` and `composer require -- a/b:1.0`, and neither does rasp.

## Dockerfile: `ADD` unpacks some archives and not others

The Dockerfile reference says that `ADD` unpacks tar archives that are plain or compressed with gzip, bzip2, xz or zstd. hadolint 2.16.1 also recommends `ADD` with DL3010 for `.Z`, `.lz`, `.lzma`, `.tZ`, `.tlz` and `.tpz`, where it would leave the archive packed, and reports DL3020 for an `ADD` of `.zst` and `.tzst`. rasp reports neither.

## Dockerfile: `$all_proxy` is known

`ALL_PROXY` and `all_proxy` are predefined like the other proxy variables, so rasp does not report SC2154 for them.

## Dockerfile: `npm install github:user/repo#v1` is pinned

npm takes the part behind `#` as the commit, tag or branch. hadolint 2.16.1 accepts `git+https://github.com/user/repo#v1` and reports DL3016 for `user/repo#v1` and for the same with `github:`, `gitlab:`, `bitbucket:` or `gist:` in front. rasp accepts all of them. Like hadolint, rasp also accepts `git@github.com:user/repo.git`, although it names no version.

## Dockerfile: more heredoc scripts are checked

hadolint 2.16.1 gives a `RUN` heredoc to shellcheck when it has no `#!` line or names one of a few interpreters, such as `#!/bin/bash`. rasp also checks a script whose `#!` line is only the path of ash, bash, dash, ksh or sh in any folder, such as `#!/bin/ash`, `#!/bin/dash` or `#!/usr/bin/bash`.

## Shell: the scripts inside of other files are checked

ShellCheck 0.12.0 reads shell files only. `rasp lint` also takes the scripts out of the files below, gives them to ShellCheck and reports each finding on the line and column of the file:

| File                                                                                            | What is one script                                                                                                                        | Shell                                                                           |
| ----------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------- |
| `Makefile`, `makefile`, `GNUmakefile`, `*.mk`                                                   | one line of a recipe, or the whole recipe with `.ONESHELL`                                                                                | `SHELL`, else `sh`                                                              |
| `.gitlab-ci.yml`, `*.gitlab-ci.yml`, YAML files in `.gitlab-ci`, `.gitlab-ci.d` or `.gitlab/ci` | `before_script` and `script` of a job together, `after_script` on its own, with `extends`, `default`, `inherit`, anchors and `!reference` | `bash -e`                                                                       |
| YAML files in `.circleci`                                                                       | each `run` step                                                                                                                           | `shell` of the step, job or executor, else `bash -e`                            |
| `action.yml`, `action.yaml`                                                                     | each `run` step of a composite action                                                                                                     | `shell` of the step                                                             |
| `package.json`                                                                                  | each entry of `scripts`                                                                                                                   | `script-shell` in `.npmrc` or `scriptShell` in `pnpm-workspace.yaml`, else `sh` |
| Markdown                                                                                        | each fenced block that starts with a `#!` line                                                                                            | the shell in that line                                                          |

Text that another program fills in first is unknown: `$(NAME)` in make, `${{ }}`, `$[[ ]]`, `<< parameters.name >>` and the tags of templates (`{{ }}`, `{% %}`, `<% %>`). A finding that touches such text is dropped, and so is one that such text could make wrong. rasp leaves a script alone when it cannot take it out safely:

- scripts for PowerShell, cmd or another program than ash, bash, dash, ksh and sh, scripts with a command of cmd such as `if exist` or `exit /b`, and jobs that run on Windows;
- a recipe with `.ONESHELL` that has a conditional inside, a makefile with `.RECIPEPREFIX` or for one of the two programs called nmake, and the lines of a `define`;
- a Markdown block, or a script with unknown text, that ShellCheck cannot read as a whole. Where it reads the whole script, only its remarks on the syntax (SC1000 to SC1999) are dropped;
- entries of `scripts` that are notes, such as `"//": "..."`;
- a YAML file that is not valid or nested more than 100 levels deep. The run counts it as skipped. An invalid `package.json` or `action.yml` is passed over.

These findings make no sense for a part of a script and are never reported in these files:

- SC1090, SC1091: a file named by `source` is searched from the folder of the script, and the folder that a CI job or make uses is not known.
- SC1128: a `#!` line that is not the first line. rasp puts a line with the shell in front of a script.
- SC1143 in a makefile: a backslash at the end of a comment. Without it, the recipe ends there.
- SC2209: `NODE_ENV=test mocha` sets the word `test` and means no command.
- SC2153, SC2154: a variable that nothing sets. Make, the CI service, npm or an earlier step sets it.
- SC2034, SC2317, SC2329 in GitLab and CircleCI files: a variable or function that nothing uses. A later step, `after_script` or an included file can use it.
- SC2164 for a `cd` at the end of a script: nothing runs after it.
- SC2016 in a CircleCI step that writes to `BASH_ENV`, where the variable belongs to a later step, and behind unknown text, which may be the name of a program such as awk.
- SC2034, SC2043, SC2050, SC2078, SC2157, SC2162, SC2170, SC2193, SC2194 and SC2195 in a script with unknown text: they compare or count values that are not known yet.

A recipe in a `.mk` file, or in a makefile with `include`, runs in the shell that the other makefile sets. Without a `SHELL` of its own it is checked as `bash -e`, so nothing is reported that only another shell forbids.

Only what ShellCheck calls an error is an error in these files. Its warnings are warnings of rasp and do not fail the run, although they do for a shell file, because most of them name a risk, such as a file name with a space in `go vet $(go list ./...)`. SC1035, SC1105, SC2045, SC2066, SC2068, SC2283, SC2284 and SC3426 are warnings too, because the script does what was meant for most values: `!(cmd)`, `((a) || b)`, `for f in $(ls)`, a loop over one quoted word, `$@` without quotes, `echo = a`, `echo === a ===` and `exit -1`. To make a rule fail the run, set it: `"shellcheck/SC2046" = "error"` in `[rules]`.

`lint --fix` never changes these files. `# shellcheck disable=` works inside of a script, and `.shellcheckrc` and the `shellcheck` settings in `.editorconfig` count from the folder of the file; a mistake in them is reported for shell files only. When ShellCheck is missing, crashes or runs into a time limit, rasp prints a warning for these files and the exit code stays as it is.

To leave out a kind of file or a folder:

```toml
[[overrides]]
files = ["**/Makefile", "vendor/**"]
rules = { shellcheck = "off" }
```

## `RASP_ACTIONLINT` and `RASP_HADOLINT` have no effect

These variables named the programs that rasp ran before it had these rules itself. When one of them is set and the project has files it was for, `rasp lint` says once that the variable has no effect.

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

## Vue: a `<select>` stays on the line of its neighbor

Vue drops the white space between two elements when it holds a line break, and shows it otherwise. For `<label>Size</label> <select></select>` Prettier 3.10.3 puts the `<select>` on a line of its own, and the space on the page is gone. rasp keeps both on one line, and keeps a line break where the source has one.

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

## Astro and Vue: a style block in indented Sass is not moved

```astro
<style lang="sass">
.card
  color: red
</style>
```

Sass rejects the indented syntax when its first line is indented. prettier-plugin-astro 1.1.2 indents this block by one step, and Prettier 3.10.3 does the same in a Vue file with `vueIndentScriptAndStyle`, so the page no longer builds. rasp leaves the block as it was written in these two cases.

## Rust: files that rustfmt would damage are left alone

rustfmt 1.11.0 deletes some code and comments that it does not print. rasp compares the tokens and the comments before and after, and leaves the file as it was when one is missing. It names the place, so you can move the comment or put `#[rustfmt::skip]` on the item. When the code is in a macro definition, only that definition stays as it was written, apart from its indent and the spaces at the end of code lines. The rest of the file is formatted, and rasp does not name the macro. For example, rustfmt turns this:

```rust
unsafe mod inner;
trait T {
    #![allow(dead_code)]
}
```

into this:

```rust
mod inner;
trait T {}
```

`crates/rasp-rustfmt/PARITY.md` lists every kind of damage that was found.

## Rust: a module that may define macros keeps its place

rustfmt 1.11.0 sorts neighbouring `mod` and `extern crate` lines, but not those with `#[macro_use]`, because the modules below one can use its macros. It does not look into `cfg_attr`, so it turns this:

```rust
#[cfg_attr(test, macro_use)]
mod macros;
mod a;
```

into this, where `a` no longer sees the macros:

```rust
mod a;
#[cfg_attr(test, macro_use)]
mod macros;
```

rasp keeps the order.

## Rust: one run is enough

For a few files, a second run of rustfmt changes its own output. rasp formats such a file until nothing changes, so it prints what rustfmt prints after its last run.

## Rust: a macro gets the tokens that were written

rustfmt 1.11.0 rewrites `m!(& &x, ((1)))` to `m!(&&x, (1))`. A macro that counts or prints its tokens then gives another result. rasp leaves such a call as it was written. That covers parentheses, `&&`, `||`, `->` and the other joined operators, `for<>`, literals and doc comments. Like rustfmt, it still changes the case of hexadecimal numbers, changes `1.0` to `1.` or back with the nightly option `float_literal_trailing_zero`, writes `a.0.1` as `a.0 .1` before style edition 2024, removes a `|` in front of the first pattern of a match arm, writes `vec!(..)` as `vec![..]`, adds or removes trailing commas, sorts `use` lines and splits or joins them with the nightly option `imports_granularity`, writes `(_, _)` as `(..)` with the nightly option `condense_wildcard_suffixes`, writes `> >` as `>>` in `assert_eq!` and `assert_ne!`, adds or removes braces around the body of a closure or match arm, drops empty statements, drops an empty `<>` and a `+` at the end of bounds, writes `;` after `break` or `return` at the end of a block, and may drop a single space at the end of a doc comment line. Only a macro that looks at those tokens one by one can see the difference.

`stringify!`, `concat!`, `concat_bytes!`, `quote!`, `quote_spanned!`, `parse_quote!` and `parse_quote_spanned!` do look at them, so their arguments keep every token, also a trailing comma. Only `float_literal_trailing_zero` still holds in the four macros for quoted code, where `2.` and `2.0` are the same value. `stringify!(a+b)` gives `"a+b"` and `stringify!(a + b)` gives `"a + b"`, so inside `stringify!` the spaces between tokens stay too, where rustfmt writes the second. The pattern of a `macro_rules!` arm also keeps every token, because `($a:expr, $b:expr,)` and `($a:expr, $b:expr)` accept different calls.

## Rust: a comment stays with its import

rustfmt 1.11.0 sorts `use`, `mod` and `extern crate` lines with the comments behind them, but it does not see a comment behind the last line. It turns this:

```rust
use std::fs;
use std::env; // only for HOME
```

into this:

```rust
use std::env;
use std::fs; // only for HOME
```

rasp moves the comment with its line. Elsewhere, when a comment behind a word would end up behind another word, rasp leaves the file or the macro as it was written.

## Rust: a range never moves code out of the file

`rasp fmt --range` keeps the changes that touch the chosen lines. Sorting `mod a;` above `mod z;` changes two places, so a range that covers one of them would delete a line or write it twice. rasp formats more lines around the range until the result holds all the code, up to the whole file, and it compares the tokens before it writes. If they still differ, it leaves the file as it was. With `--check` that is an error, because the lines were not checked.

## Rust: an import that may be a function stays beside its module

This needs a nightly toolchain and `imports_granularity = "One"` or `"Crate"`. rustfmt 1.11.0 can join `use m::{x, Z};` and `use m::x::Y;` to `use m::{x::{self, Y}, Z};`. When `m` has a function or a macro `x` next to the module `x`, `self` imports the module only and the code no longer compiles, or calls another `x`. `use alloc::{vec, vec::Vec};` in a `no_std` crate loses `vec!` like that.

rasp writes `use m::{x, x::Y, Z};`, a form that rustfmt also writes for other orders of the same imports, when the file has a call `x(..)`, `x::<T>(..)` or `x!(..)` or names `x` in an attribute, and for every import with a visibility, because other files may use the function. With `"Crate"`, `pub use x;` and `pub use x::Y;` still become `pub use x::{self, Y};`, because a path of one name is a crate since the 2018 edition. They stay apart in a file that defines a function or a macro `x` or has a `*` import, which may bring one. It looks at names and not at scopes, so this can happen for a module that has no such function. rasp does not see a function that is only passed on, as in `map(x)`, a constant, or a use in another file of a private import.

## Rust: a block doc comment keeps its stars

rustfmt 1.11.0 moves the stars of a block doc comment below each other:

```rust
/**
  * one
    * nested
*/
fn f() {}
```

rustdoc removes stars only when the same indent stands before all of them. So this list turns into a paragraph once the stars are aligned. rustfmt also removes two spaces at the end of a line in such a comment, which are a line break in Markdown. It writes tabs in front of code as spaces too, also inside a string of a doctest. rasp keeps a block doc comment as it was written when the text that rustdoc reads would change. The other docs of the same item count too, that is `///`, `#[doc = "..."]` and `//!`: a line with only spaces after `/**` separates the comment from the docs above, and rustfmt removes it. A `doc` inside `#[cfg_attr(...)]` is not looked at. In the body of a `macro_rules!`, a doc comment that would change keeps the whole macro as it was written, apart from its indent and the spaces at the end of code lines. With `hard_tabs = true` and a `tab_spaces` other than 4, that includes indented lines, because Markdown counts a tab as 4 columns.

## Rust: a comment keeps its meaning under nightly options

`wrap_comments`, `normalize_comments` and `format_code_in_doc_comments` need a nightly toolchain. With them, rustfmt 1.11.0 can join a heading with the paragraph above it, split the address of a link, or move the second half of a long line of indented code out of the code. It turns this:

```rust
/// Some words that are long enough to wrap them.
/// # Heading
fn f() {}
```

into this with `wrap_comments = true` and `comment_width = 40`:

```rust
/// Some words that are long enough to
/// wrap them. # Heading
fn f() {}
```

rasp keeps such a comment as it was written, or makes only the changes that need no option, and formats the rest of the file.

## Rust: the value of a loop stays unused

rustfmt 1.11.0 removes the `;` after every loop. Two runs turn `|| { loop { break 1 }; }` into `|| loop { break 1; }`, which returns 1 instead of nothing. rasp keeps the `;` when the loop contains a `break` with a value, or a macro call that could hide one.

## Rust: a file that opts out is left untouched

With `#![rustfmt::skip]` or `disable_all_formatting = true`, rustfmt still turns Windows line endings into Unix ones when it reads from standard input. It also formats a file with `#![rustfmt::skip]` when a module with `#[cfg_attr(.., path = "..")]` leads to it. rasp leaves the file untouched in both cases.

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

Prettier 3.10.3 needs two runs. The first one prints `type Id = // from the API` with the type below it, and the second one moves the comment to a line of its own. One run of `rasp fmt` writes the second result:

```ts
type Id =
  // from the API
  Brand<string>;
```

## TypeScript: a comment before a long union goes behind the first `|` in one run

```text
type Status = // from the API
  /* v2 */ (FirstVeryLongTypeName | SecondVeryLongTypeName | ThirdVeryLongTypeName);
```

Prettier 3.10.3 needs two runs. The first one removes the parentheses and keeps the comment before the `|`, and the second one moves it behind. The same happens without parentheses when the comment stands before the `=`. rasp prints the result of the second run at once:

```ts
type Status =
  // from the API
  | /* v2 */ FirstVeryLongTypeName
  | SecondVeryLongTypeName
  | ThirdVeryLongTypeName;
```

In `A // a` followed by `& // b` and a union in parentheses, Prettier prints `// b` at the start of the line in its first run and indents it in the second. rasp indents it at once.

## TypeScript: a comment before a union inside a union of one member stays on the line before

With the source:

```text
type Status = Known | (|
  // from the API
  (First | Second));
```

Prettier 3.10.3 prints the comment on a line of its own above `| (First | Second)`. rasp prints it behind `Known`. Without the second `|`, both print it on its own line.

## TypeScript: a line comment between two objects of an intersection stays on its line

```ts
type Options = { name: string } &
  // set by the server
  { id: number };
```

The first run of Prettier 3.10.3 prints `} & // set by the server`, and the second one moves the comment behind the last `;`, away from the object it describes. rasp keeps it on its own line above that object.

## TypeScript: a comment of several lines at the end of `(X | null)[]` stays in the parentheses

```ts
type Rows = (
  | Row
  | null /* missing
  rows */
)[];
```

This holds for a comment that starts on the line of the last member. Prettier 3.10.3 moves it behind the `)`. The `[]` then stands on a new line, and TypeScript ends the type before it: the second run of Prettier prints `type Rows = Row | null;` and `[];`. rasp keeps the comment inside and puts every member on its own line, also before `["a"]` and before the `?` of a tuple element.

In two pairs of parentheses, as in `((Row | Cell) /* one`, `two */)[]`, both keep the comment inside, and Prettier leaves `Row | Cell` on one line.

## TypeScript: comments on both sides of the last parenthesis of a union keep their order

```text
type Rows = (Row | (Cell | Head // the first
/* the second */) /* the third */)[];
```

Prettier 3.10.3 prints `/* the third */` before `/* the second */`. rasp prints them in the order of the source.

## TypeScript: a comment of several lines between a type and its `[` goes into the brackets

```ts
type Name = Row[/* the
  key */ "name"];
```

For the same comment between `Row` and the `[`, inside parentheses, Prettier 3.10.3 puts the `[` behind the last line of the comment. TypeScript ends the type before it: the second run of Prettier prints `type Name = Row;` and `["name"];`. rasp moves the comment behind the `[`. Before `extends` and `is` it goes behind the keyword. When a `prettier-ignore` comment also stands before the `[`, the keyword or the `?` of a tuple element, rasp keeps the whole type as written, and before `extends` the whole conditional type with both branches.

## TypeScript: several `//` comments behind `extends`, `is` or `[` stay in order

```ts
type Last<T> =
  T extends // the first line
  // the second line
  (infer U)[]
    ? U
    : never;
```

Prettier 3.10.3 prints one comment, `// the second line // the first line`, and its second run moves that behind the type. rasp keeps both comments in their order. Behind `is` and `[` it also indents the type below them.

## CSS, SCSS and Less: a comment before the first path of an @import breaks the line

```scss
@import /* the
  base */
  "base";
```

When the comment spans several lines, Prettier 3.10.3 prints the paths on the line where the comment ends. rasp starts a new line behind the comment. In a list with a `url()`, a media query or an interpolated path it also puts every path on its own line and indents the first one by one more step. It does the same after a `//` comment when a media query follows the first path.

After a `//` comment Prettier keeps a media query on the line of its path and puts every path of a list on its own line. rasp starts a new line before the media query of a single path, and keeps `url(a.css), url(b.css)` on one line. A list of plain paths prints the same in both.

## SCSS: a `//` comment in the `supports()` of an @import opens the parentheses only at the end

```scss
@import "base" supports(not // old browsers
  (display: grid));
```

Prettier 3.10.3 puts the `)` of `supports()` on a line of its own when a `//` comment stands anywhere inside. Sass allows no space before that `)` behind `not (display: grid)`, `selector(a > b)` and `font-format(woff2)`, so the file no longer compiles. rasp opens the parentheses of a condition only when the comment stands right before the `)`.

## TypeScript: a comment between the name of a class or interface and its type parameters goes behind the `<`

```ts
class Table</* the row */ Row> {}
```

For `class Table /* the row */ <Row> {}` Prettier 3.10.3 prints `class Table/* the row */ <Row> {}`. The same goes for an interface.

After `interface Table // the row` with `<Row> extends Rows {}` on the next line, Prettier prints the comment behind the `>` and breaks the line there. rasp prints `interface Table<Row> extends Rows {} // the row`, or the comment as the first line of the body when the interface has members. A class prints as in Prettier.

## JavaScript: a comment in front of an argument list makes no type cast

```js
node = new Node /** @type {Options} */({ value });
```

Prettier 3.10.3 moves the comment into the parentheses:

```js
node = new Node(/** @type {Options} */ { value });
```

rasp leaves the comment in front of the `(`, so formatting adds no cast of the first argument.

## TypeScript: a comment inside a negative number type stays there

With the source:

```text
type Unset = - /* no value */ 1;
```

Prettier 3.10.3 puts the comment and the number into parentheses, which is no valid TypeScript, so a second run fails:

```text
type Unset = -(/* no value */ 1);
```

rasp leaves the type as written.

## JSX: a tag without attributes that has a line comment in its name stays as written

```text
page = <Menu. // rows
  Item></Menu.Item>;
```

rasp keeps the source of such a tag. Prettier 3.10.3 prints the comment behind the `>`. In a tag inside another one, that is text that the page shows. A tag with attributes prints as in Prettier.

## JSX: a line comment behind the `=` of an attribute stays in the tag

```text
page = (
  <p>
    <code title= // from the shop
      "Offers">
      name
    </code>
  </p>
);
```

Prettier 3.10.3 moves the comment behind the `>`, where it is text that the page shows:

```text
page = (
  <p>
    <code title="Offers"> // from the shop
      name
    </code>
  </p>
);
```

rasp keeps it in the tag:

```jsx
page = (
  <p>
    <code
      title="Offers" // from the shop
    >
      name
    </code>
  </p>
);
```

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

type Sizes = number[/* one
 */];
```

Prettier 3.10.3 prints `static async // from the API` with `load() {}` on the next line, which is a property `async` and a method `load`. The same happens behind `static` with `override`, `readonly`, `accessor` and `abstract`. A comment behind `async *` or `async [` stays there, as in Prettier.

Prettier prints the comment of the type in front of the `[`. The code is then a type `Shop` and a separate array. In front of `extends` in a conditional type and `is` in a type predicate without `asserts`, the result does not parse.

The same happens to a multi-line comment in the brackets of an array type: Prettier prints `type Sizes = number /* one */[];` over two lines. A `[` on a later line does not continue the type, so `Sizes` is then a plain `number`.

rasp leaves these comments where they are, also where Prettier's result would be valid.

A comment on its own line behind the last type of `(A | B)["id"]` stays in the parentheses. Prettier moves it into the brackets.

## JavaScript and TypeScript: ignored code keeps the parentheses it needs

```text
(function ( ) {}  .a /* prettier-ignore */).b;
```

Prettier 3.10.3 prints ignored code without the parentheses around it. What is left does not parse, or is another program:

```js
function ( ) {}  .a /* prettier-ignore */.b;
```

The same happens to ignored code that starts with `{`, `class`, `async function`, a decorator, `let [` or `let as`, wherever that means something else: at the start of a statement and, depending on the token, behind `=>`, behind `export default` or in the head of a `for` loop. rasp keeps the parentheses:

```text
(function ( ) {}  .a) /* prettier-ignore */.b;
```

## JavaScript and TypeScript: an ignored `new` without arguments keeps its parentheses

```js
(new   Shop) // prettier-ignore
(1);
```

Prettier 3.10.3 leaves out the parentheses, so `Shop` takes the `(1)` as its own arguments. rasp keeps them.

With `/* prettier-ignore */` in front of the `)`, Prettier's second run formats the code as well and prints `new Shop(/* prettier-ignore */ 1)`. rasp prints `new Shop()(/* prettier-ignore */ 1)`.

## C and C++: a file that clang-format never stops changing is left as written

A list of macro calls can make clang-format 23.1.8 indent its lines one step
further on every run. `src/pcre2_match.c` of PCRE2 10.46 is such a file: it
still changes after 20 runs.

clang-format writes a different file every time. rasp repeats the formatting up
to 128 times, and when the text still changes it leaves the file as written, so a
second `rasp fmt` changes nothing. It names the file and the run exits with 2,
with `--check` too.

## Svelte: a script or a style that does not parse fails `rasp fmt --check`

prettier-plugin-svelte 4.2.0 prints the syntax error of a `<script>` or a
`<style>`, keeps its code, and `prettier --check` passes once the rest of the
component is formatted. rasp also keeps the code, but `rasp fmt --check` fails
and names the file, as it does for every file it could not check. List the file
in `.prettierignore` to skip it.

## GraphQL: a comment behind an opening bracket or a name stays in front of what follows

```graphql
{
  f( # three
    a: 1
  )
}

type A implements B & C { # one
  d: E
}
```

Prettier 3.10.3 ties such a comment to the name in front of it and prints it at the end of the line. It then passes the argument it speaks of, or breaks the list of interfaces:

```text
{
  f(a: 1) # three
}

type A implements B &
  C { # one
  d: E
}
```

rasp prints the source as it is: a comment behind `(` stays there, and the interfaces stay on their line. Prettier prints the same when the arguments are too long for one line. A comment between a field and its directive or behind the `=` of a union also stays in front of what follows it.

## GraphQL: a file that holds only comments stays as written

Prettier 3.10.3 stops with `Unexpected <EOF>` on a `.graphql` or `.gql` file in which every line is empty or a comment. Such a file has nothing to format and is often a query that somebody switched off for a while. rasp leaves it as it is, and counts it as skipped with a warning that names it. `rasp fmt --check` and a strict run then exit `2`.

## JavaScript and TypeScript: an ignored expression that starts with an object, a function or a class keeps its parentheses

```js
const ratio = () =>
  // prettier-ignore
  ({}  / total);
```

Prettier 3.10.3 leaves out the parentheses and prints `{}  / total` behind the arrow. The `{` then opens the body of the function, and the file no longer parses. rasp prints `({}  / total)`. The same holds for an expression that starts a statement, such as `(function () {}  ())` or `(let  [a] = 1)`, and for a called function behind `export default`.

## JSX: an element in front of a `<` keeps its parentheses behind another operator

```jsx
x = a + (<div />) < b;
```

Prettier 3.10.3 prints `a + <div /> < b`, which reads as two elements in a row and no longer parses. rasp prints `a + (<div />) < b`. For `(<div />) < b` both keep the parentheses.

## TypeScript: `a < b, c > d` in a list does not turn into type arguments

```ts
scale((width < limit), height > (min || 1));
scale(
  width < limit,
  someVeryLongNameOfTheFirstValue > anotherVeryLongNameOfTheSecondValueToCompare,
);
```

TypeScript reads `width<limit, height>(min || 1)` as a call with type arguments. Prettier 3.10.3 removes the parentheses of the first line, so two arguments become one. rasp keeps them, and also adds them where a `(`, a template or a regular expression follows the `>`.

A line break behind the `>` has the same effect: Prettier breaks the line there, and TypeScript reports a syntax error. rasp keeps the right side on the line of the `>`, also when the line gets too long.

Both hold for arguments, arrays and expressions joined by commas, in TypeScript files only, and only where TypeScript could read everything between the `<` and the `>` as types. NOTES.md lists the forms that rasp still misses. In `scale(i < items.length - 1, a > (b || c))` it can't, so rasp prints that as Prettier does. For a few rare forms rasp is more careful than needed, such as three comparisons in a row (`a < b < c`).

## TypeScript: a function type behind `extends` keeps the parentheses that TypeScript needs

```ts
type Handles<T> = T extends ((value: T extends string ? 1 : 2) => void)
  ? true
  : false;
```

Prettier 3.10.3 removes the parentheses around the function type. TypeScript then reports a syntax error, because it reads no conditional type in the parameters of a function there, also not in a function type that is the type of such a parameter, or the default or the constraint of a type parameter. The same holds for a function type that is the constraint of an `infer`.

The same holds for a function that returns another one with a constraint at its end, such as `T extends (() => () => infer U extends string) ? U : never`. A conditional type at the end of the function, with such a constraint in its last branch, counts too. Without the parentheses the `?` no longer belongs to the outer type.

An `infer` in front of `extends` keeps its parentheses when its constraint would take that `extends`, such as `(infer V extends () => A) extends B ? C : D`. Prettier 3.10.3 removes them, and the type gets another meaning.

A conditional type between `<` and `>` in front of a value keeps its parentheses when a function type stands in one of its branches: `<(A extends B ? () => C : D)>value`. TypeScript reads the text that Prettier 3.10.3 prints as the start of an arrow function.

## TypeScript: `?A`, `A?`, `!A` and `x is A` keep the parentheses that their place needs

```ts
type List = (?A)[];
type Other = ((A)?) | B;
type Check = (this is A)[];
```

TypeScript reads the types of JSDoc also outside of comments, only to report them, and a type predicate also where it is not allowed. Prettier 3.10.3 prints `?A[]`, `A? | B` and `this is A[]`, which have another meaning or can't be read again. Where the text of Prettier keeps its meaning, rasp prints the same.

## TypeScript: an ignored union of one member keeps its `|`

```ts
let size: Size<
  | (
    | "a"  // one
    | "bb" // two
  ) // prettier-ignore
>;
```

rasp keeps the ignored type as it is, also in the next run. Prettier 3.10.3 removes the first `|` and the parentheses, so the text below an ignore comment changes. The same holds for an intersection of one member with its `&`.

## TypeScript: a comment on its own line behind a type in a template literal type stays in its braces

```ts
type Key =
  `${Name
  // the name of the key
  }-${Id}`;
```

Prettier 3.10.3 moves the comment into the braces of the next type, in front of `Id`. rasp keeps it behind `Name`.

## Python: stdin follows the config of a parent folder

`ruff format --stdin-filename a.py` looks for a config only in the folder it runs in when the name is relative. A `ruff.toml` or a `requires-python` one folder up is skipped without a word, while `ruff format a.py` in the same folder follows it. An editor that sends the file through stdin then writes other code than the command line does. rasp uses the config of the parent folder in both cases, for `rasp fmt` and for `rasp lint`. A parent config with `fix = true` therefore also applies to `rasp lint --stdin-filename a.py -`.

## Python: a file cannot be given beside stdin

`ruff check --stdin-filename a.py b.py` checks only stdin, prints a warning about `b.py` and can still exit 0. rasp exits 2 and names `b.py`, because it was not checked.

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

terraform 1.17.3 formats `resource /* why */ "a" "b" {}` as `resource "a" "b" {}`. rasp keeps the comment.

## Shell, Swift, Dart, Rust, PHP and Ruby: a file that would lose a comment stays as written

rasp compares the comments before and after formatting. When every word of a comment is gone, from the comments and from the whole file, rasp leaves the file as it is and names the comment. A comment that loses only some of its words is not noticed. `minify = true` in `[fmt.shell]` removes comments on purpose, so nothing is compared there.

## Ruby: a comment between block arguments stays

RuboCop's layout rules delete a comment between the block arguments, as in `{ | # why` with `line|` below it. rasp keeps the comment and the line break behind it.

## Rust: a macro call with empty angle brackets stays as written

rustfmt drops `<>` from the arguments of a macro, so `m!(F<>)` becomes `m!(F)` and the macro receives other tokens. rasp reports the file and leaves it as it is.

## Swift: a file whose comment would be printed twice stays as written

swift-format 6.4.4 prints a comment of several lines between a name and its arguments, `e /* a` and `b */ ()`, two times. rasp reports the file and leaves it as it is.

## Shell: an end mark that starts with a hyphen keeps its space

shfmt 3.15.0 prints `cat << -E` as `cat <<-E`. The shell then looks for the end mark `E` instead of `-E` and reads the rest of the script as text. rasp keeps the space.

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

## Go: a `// +build` line that says more than the `//go:build` line stays

```go
//go:build linux
// +build linux // the old form
// +build see issue 123

package p
```

gofmt 1.27.5 writes the `// +build` lines anew from the `//go:build` line, so notes and other tags in them are lost. rasp keeps all `// +build` lines of such a file as they are. `gofmt -l` still names the file.

## Python: six inputs are refused because Ruff would break them

Ruff 0.17.7 removes the empty line below a backslash in a `# fmt: off` block, which joins two statements into one. A comment between the star and the name of a type parameter (`def f[*  # comment`) disappears, and so does a comment behind `{x=!r`, also when another one stands in front of the `!`. Ruff's own checks fail on a comment beside a conversion that has a format, `{x!r  # comment` and `:>3}` below it. A comment between `await` and a value in brackets loses the outer brackets, and the result is not Python. The same happens behind `yield`: `x = (yield  # comment` with `(a, b))` below becomes two statements. `with ((a, b)): pass` enters one tuple, and Ruff prints `with (a, b):`, which enters `a` and `b`. `with ((a := b),): pass` enters `b`, and Ruff prints `with (a := b,):`, which enters a tuple. rasp reports these files and leaves them as they are.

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

## Markdown: an emphasis beside a line separator keeps its stars

For CommonMark the line separator (U+2028) is no space. Prettier 3.10.3 turns `*a*` in front of it into `_a_`, which is shown with its underscores. rasp keeps the stars.

## Markdown: a `<pre>` inside a line keeps its spaces

A browser shows every space between `<pre>` and `</pre>`, also in a table cell, as terraform-docs writes them for the type of a variable. Prettier 3.10.3 joins them, so `<pre>object({<br>    a  = b<br>})</pre>` loses its indent and its columns on the page. rasp keeps them.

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

## JavaScript: a comment of several lines above a returned `a.b++` goes into parentheses

```text
function f() {
  return a
    /* b
     */ .c++;
}
```

Prettier prints the comment directly behind `return`.
JavaScript ends the statement at the line break in the comment, so the function returns nothing.
The same comment behind `throw` is a syntax error, and behind `yield` it ends the expression.

```text
function f() {
  return /* b
     */ a.c++;
}
```

rasp puts the comment and the value in parentheses, as Prettier does for `a.c`.

```js
function f() {
  return (
    /* b
     */ a.c++
  );
}
```

## JavaScript: a type cast on the left of an assignment stays there

With the source:

```text
if (a !== (/** @type {any} */ (b)[c] ??= d(b))) {
}
```

Prettier 3.10.3 puts the comment in front of the parentheses. It then casts the whole assignment and no longer `b`, and the next run drops the parentheses around `b`:

```text
if (a !== /** @type {any} */ ((b)[c] ??= d(b))) {
}
```

rasp prints the source as it is.

## JavaScript: a type comment in front of the arguments does not become a type cast

With the source:

```text
f /** @type {T} */((a, b));
```

Prettier 3.10.3 prints the comment in front of the parentheses around `a, b`, where TypeScript reads it as a type cast:

```text
f(/** @type {T} */ (a, b));
```

rasp keeps the comment on its side of the parenthesis:

```text
f /** @type {T} */((a, b));
```

## JavaScript: a type cast stays a type cast behind another comment

With the source:

```text
x = /*
 *//** @type {T}
 */ (a).b;
```

Prettier 3.10.3 reads the two comments as one that is no type comment, and drops the parentheses of the cast:

```text
x =
  /*
   *//** @type {T}
   */ a.b;
```

rasp keeps them:

```text
x =
  /*
   *//** @type {T}
   */ (a).b;
```

## JavaScript: a broken ternary does not become a call without semicolons

With `experimentalTernaries: true`, a condition that does not fit on its line goes into parentheses. With `semi: false`, Prettier 3.10.3 prints that parenthesis at the start of a line without a `;` before it. The statement above it then becomes a call. rasp prints the `;` where the statement above would take the parenthesis.

With the source:

```text
start();
(a ? b : c) ? d : e;
```

Prettier prints the following, which calls the result of `start()`:

```text
start()
(
  a ? b : c
) ?
  d
: e
```

rasp prints:

```text
start()
;(
  a ? b : c
) ?
  d
: e
```

## JavaScript: comments in front of a leading operator stay there when a type cast follows

With `experimentalOperatorPosition: "start"` and the source:

```text
ready =
  loaded // from the cache
  // or from the server
  || /** @type {boolean} */ (fetched);
```

Prettier 3.10.3 moves the second comment behind the operator, and the next run moves it back, so the file never settles:

```text
ready =
  loaded // from the cache
  || // or from the server
  /** @type {boolean} */ (fetched);
```

rasp prints the first form.

## JavaScript: comments in the condition of a ternary stay where they are

With `experimentalTernaries: true`, Prettier 3.10.3 prints a comment inside an empty call or array of the condition a second time, and once more on every further run. rasp prints it once.

With the source:

```text
const value = list(/* all */) ? some : none;
```

Prettier prints:

```text
const value =
  list(/* all */) ? some
    /* all */
  : none;
```

rasp prints the line as it is.

A type cast before a condition that Prettier puts into parentheses then covers the whole condition instead of its first name. rasp breaks such a condition without parentheses. With the source:

```text
check(/** @type {Host} */ (node).firstElementChild.shadowRoot.activeElement.isConnected ? node : null);
```

Prettier prints:

```text
check(
  /** @type {Host} */ (
    (node).firstElementChild.shadowRoot.activeElement.isConnected
  ) ?
    node
  : null,
);
```

rasp prints:

```text
check(
  /** @type {Host} */ (node).firstElementChild.shadowRoot.activeElement
    .isConnected ?
    node
  : null,
);
```

## TypeScript: `let` in front of `as` keeps its parentheses in the head of a loop

Prettier 3.10.3 prints `for ((let) as Shop;;);` as `for (let as Shop; ;);`, which does not parse. rasp keeps the parentheses, as Prettier does at the start of a statement.

## TypeScript: an ignored member without a semicolon ends its line

```text
type Shop = { a:  B /* prettier-ignore */
  c: D };
```

Prettier 3.10.3 puts both members on one line, `{ a:  B /* prettier-ignore */ c: D }`, which does not parse. rasp gives each a line of its own.

## TypeScript: a comment of several lines stays in front of the `.`

With the source:

```text
type T = A // b
 /* c
 */ .B extends C ? 1 : 2;
```

Prettier 3.10.3 moves the comment behind the `.` and writes the line comment into it:

```text
type T = A./* c // b
 */ B extends C
  ? 1
  : 2;
```

TypeScript ends the name at a `.` before a new line that goes on with a name and a keyword, so this is a syntax error. rasp keeps both comments in front of the `.`:

```text
type T =
  A // b
  /* c
   */ .B extends C
    ? 1
    : 2;
```

## TypeScript: `// @ts-ignore` stays above the member or the type it is for

```ts
client
  // @ts-ignore
  .internal.reset();
```

TypeScript applies `// @ts-ignore` and `// @ts-expect-error` to the line below. After two runs Prettier 3.10.3 prints `client.internal // @ts-ignore` and then `.reset();`, so the error in `.internal` comes back. rasp keeps the comment above its member, and above the type in `Row[...]` and behind `extends` and `is`.

The same goes for the type of an interface member, a named tuple member or a mapped type. For `name:` with `// @ts-ignore` and `Missing;` on the next lines, Prettier prints `name: // @ts-ignore` in the first run and `name: Missing; // @ts-ignore` in the second. rasp stays with the result of the first run. A comment between the name and the `:`, also in a class, stays there as well. All of this holds for `eslint-disable-next-line`, `oxlint-disable-next-line`, `biome-ignore` and `deno-lint-ignore` too.

## TypeScript: a comment of several lines inside two pairs of parentheses

With the source:

```text
type A = ((B | C) /* one
 two */)[];
```

Prettier 3.10.3 prints `B | C` on one line. rasp breaks the union, one member to a line. Both keep the comment behind `C`.

## SCSS: a sign behind a comment that touches the value stays an operator

```scss
margin: 10px /* gap */ - $a;
```

This is what rasp prints for `margin: 10px/* gap */ -$a;`. Sass subtracts there, because no space follows `10px`. The same goes for a `//` comment. Prettier 3.10.3 prints `10px /* gap */ -$a`, which Sass refuses as ambiguous. Sass does not calculate the value of a custom property, so in `--gap: 0/* gap */ -$a` the sign stays where it is, except inside `#{}`.

## JavaScript and TypeScript: in a Biome project, a comment that Biome would drop stays

Biome 2.6.12 prints the following without the comments:

```text
x = class extends // why
B {}
import { a } /* why */ from "a";
```

It also drops a comment behind the head of a function whose body starts with a directive, and text beside the values of a `test.each` table. rasp keeps the comment beside the braces of an import, and leaves a table with such text as it is written. Where it cannot keep a comment, it names the comment and its line, leaves the file as it is and ends with exit code 2.

## HTML: a size in `srcset` that is too large or too exact for a number stays as written

Prettier 3.10.3 prints `a.png 1e400x` as `a.png Infinityx`, and `a.png 9007199254740993w` as `a.png 9007199254740992w`. rasp keeps the whole `srcset` as it is written.

## Markdown: an escaped line break in the target of a link stays escaped

Prettier 3.10.3 prints `[a](b&#10;c)` with a real line break in the target, and the link becomes text. rasp prints `[a](<b&#10;c>)`.

## Java: an unfinished tag in a Javadoc comment keeps the text behind it

```java
/** <p>a</p b <i>c</i> */
class A {}
```

google-java-format 2.0.0 reads everything from `</p` to the next `>` as one tag and drops it, so `ac</i>` is left. rasp keeps the text. It also keeps a `<p>` with attributes at the start of a comment, which google-java-format drops.
