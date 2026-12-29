The Handlebars formatter of [rasp](https://github.com/pulkitxm/rasp). It is a port of the Glimmer printer of
[Prettier](https://github.com/prettier/prettier) 3.10.3 with its own parser for the grammars of
[Handlebars](https://github.com/handlebars-lang/handlebars-parser) and
[`@glimmer/syntax`](https://github.com/emberjs/ember.js/tree/main/packages/%40glimmer/syntax).
The caller formats the scripts, styles and front matter inside a template.

After it formats a template it reads the result again and compares the two trees. When they differ, `format` returns an
error instead of the text.

`tests/cases/prettier.json` holds the Handlebars fixtures of Prettier.
