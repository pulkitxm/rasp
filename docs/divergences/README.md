# Divergences

Places where `rasp fmt` deliberately prints something other than the formatter it otherwise matches, because matching it would change what the code does or renders. Each one has a file of its own.

## Astro

- [Text inside a component keeps its edge whitespace](astro-component-text.md)

## CSS and SCSS

- [A comment inside a statement stays where it was written](css-comments.md)
- [Two spaces after an escape stay](css-escape-spaces.md)
- [A slash has the same space on both sides](css-slash-spaces.md)
- [A comma at the end of a value stays where it has a meaning](css-trailing-commas.md)
- [A variable of another language keeps its capitals](css-variable-case.md)
- [A map key with several parts stays on one line](scss-map-keys.md)
- [A number in a string inside `#{}` keeps its digits](scss-numbers-in-strings.md)
- [An operation in parentheses is no list](scss-operations-in-parentheses.md)

## EditorConfig

- [A comment can follow a section header](editorconfig-comments.md)

## GraphQL

- [A text value keeps the spaces at its ends](graphql-text-spaces.md)

## Helm

- [Chart templates are left alone](helm-templates.md)

## HTML

- [The ends of a conditional comment stay in one piece](html-conditional-comments.md)
- [Expressions of a Fluid template stay as written](html-fluid-expressions.md)
- [Markdown inside an element stays as written](html-markdown-attribute.md)
- [Pages of October CMS and Winter CMS stay as written](html-october-pages.md)
- [Pages with server code stay as written](html-server-code.md)
- [`white-space` and `display` in a `style` attribute count](html-style-attribute.md)
- [Django and Jinja tags stay as written](html-template-tags.md)

## JavaScript

- [`lint --fix` keeps a regex test on a value that may not be a string](javascript-lint-fix-regex-test.md)
- [A line comment behind the `(` of a named function stays there](js-comment-behind-parenthesis.md)
- [A comment that ends a line does not move in front of a token that needs its line](js-comments-at-line-ends.md)
- [An ignored expression that needs its parentheses keeps the comment inside them](js-ignored-expressions.md)
- [A template tag that is a statement stays on its line](js-template-tag.md)
- [A comment at the end of a nested closing tag stays in the tag](jsx-comment-in-closing-tag.md)
- [A line comment before the `=` of a type alias gets its own line](ts-comment-before-type.md)
- [Two line comments around a `;` stay two comments](ts-comments-around-semicolon.md)

## Kotlin

- [The semicolon of an empty `else` is not dropped](kotlin-empty-else.md)

## Markdown

- [Attribute lines of kramdown and Python-Markdown stay next to their block](markdown-attribute-lines.md)
- [A hard line break beside a template tag stays](markdown-break-beside-tag.md)
- [A code span line that would open a block stays indented](markdown-code-span-lines.md)
- [Code keeps the spaces at the end of its lines](markdown-code-spaces.md)
- [A list item that holds only dashes stays a list item](markdown-dash-items.md)
- [The blocks inside a definition stay there](markdown-definitions.md)
- [The section name of an Internet-Draft stays on its line](markdown-draft-sections.md)
- [Front matter ends only at a line of its own](markdown-front-matter-end.md)
- [A heading keeps the `#` in its text](markdown-heading-hashes.md)
- [Code between highlight tags stays as written](markdown-highlight-tags.md)
- [An HTML block below a list stays outside of it](markdown-html-block-below-list.md)
- [A code block with an include line stays as written](markdown-include-lines.md)
- [The label of a link stays as written](markdown-link-labels.md)
- [A long rule on the first line is no front matter](markdown-long-rule.md)
- [MkDocs pages keep what their renderer reads](markdown-mkdocs.md)
- [A nested list keeps the blank line above it](markdown-nested-list-blank-line.md)
- [Front matter without a closing line stays as written](markdown-open-front-matter.md)
- [A math block without an end gets none](markdown-open-math.md)
- [A pipe after two backslashes stays in its cell](markdown-table-backslash-pipes.md)
- [A pipe in a link of a table cell stays escaped](markdown-table-link-pipes.md)
- [A tag line directly below a list item or a quote continues its text](markdown-tag-lines.md)
- [Content of a list item below a template tag stays there](markdown-template-tag-in-list.md)

## MDX

- [A file is never formatted into something MDX reads differently](mdx.md)

## PHP

- [An empty file stays empty](php-empty-file.md)
- [`lint --fix` leaves out fixes that can change the program](php-lint-fix.md)
- [The project's oldest PHP version decides the syntax](php-version.md)

## Python

- [Notebooks: integers keep every digit](notebooks-wide-integers.md)
- [No dependency findings when the dependencies are dynamic](python-dynamic-dependencies.md)

## Ruby

- [`lint --fix` leaves out corrections that change the program](ruby-lint-fix.md)

## Shell

- [`lint --fix` leaves out fixes that can change the script](shell-lint-fix.md)

## SQL

- [ClickHouse engines and types keep their case](sql-clickhouse-case.md)
- [LT07 reports every closing bracket](sql-closing-brackets.md)
- [A comment after a long statement stays behind it](sql-comment-after-statement.md)
- [LT06 leaves Oracle functions alone](sql-oracle-functions.md)
- [Text that a space would change keeps its spacing](sql-spacing.md)
- [A bracketed query after WITH does not stop LT08](sql-with-brackets.md)

## Swift

- [The line after a shebang stays on its own line](swift-shebang.md)

## YAML

- [A block text that ends the file gains no line break](yaml-block-text-end.md)
- [A comment below a block text in a list stays a comment](yaml-comment-below-text.md)
- [Template values in double braces stay together](yaml-double-braces.md)
- [A file that only ERB makes valid stays as written](yaml-erb.md)
- [An escaped space at the end of a line stays](yaml-escaped-space.md)
- [Indented front matter stays as written](yaml-indented-front-matter.md)
- [A text in front matter keeps its number of blank lines](yaml-kept-blank-lines.md)

## Files

- [`.inc`, `.scd`, `.syntax`, `.yy` and `.ice` files are left alone](files-left-alone.md)
- [GCC machine descriptions named `.md` are left alone](gcc-machine-descriptions.md)
- [Shader headers named `.sh` are left alone](shader-headers.md)
- [Spelling: encrypted files are left alone](spelling-encrypted-files.md)
