# Divergences

Places where `rasp fmt` deliberately prints something other than the formatter it otherwise matches, because matching it would change what the code does or renders. Each one has a file of its own.

## Astro

- [Text inside a component keeps its edge whitespace](astro-component-text.md)

## CSS and SCSS

- [A variable of another language keeps its capitals](css-variable-case.md)
- [A number in a string inside `#{}` keeps its digits](scss-numbers-in-strings.md)

## HTML

- [Markdown inside an element stays as written](html-markdown-attribute.md)
- [Pages with server code stay as written](html-server-code.md)
- [Django and Jinja tags stay as written](html-template-tags.md)

## Markdown

- [Attribute lines of kramdown and Python-Markdown stay next to their block](markdown-attribute-lines.md)
- [A code span line that would open a block stays indented](markdown-code-span-lines.md)
- [The blocks inside a definition stay there](markdown-definitions.md)
- [The section name of an Internet-Draft stays on its line](markdown-draft-sections.md)
- [An HTML block below a list stays outside of it](markdown-html-block-below-list.md)
- [A code block with an include line stays as written](markdown-include-lines.md)
- [A link label keeps its escapes](markdown-link-labels.md)
- [MkDocs pages keep what their renderer reads](markdown-mkdocs.md)
- [A tag line directly below a list item or a quote continues its text](markdown-tag-lines.md)

## MDX

- [A file is never formatted into something MDX reads differently](mdx.md)

## PHP

- [The project's oldest PHP version decides the syntax](php-version.md)

## Python

- [Notebooks: integers keep every digit](notebooks-wide-integers.md)

## Swift

- [The line after a shebang stays on its own line](swift-shebang.md)

## YAML

- [Template values in double braces stay together](yaml-double-braces.md)
- [A file that only ERB makes valid stays as written](yaml-erb.md)
- [Indented front matter stays as written](yaml-indented-front-matter.md)
- [A text in front matter keeps its number of blank lines](yaml-kept-blank-lines.md)

## Files

- [`.inc`, `.scd`, `.yy` and `.ice` files are left alone](files-left-alone.md)
