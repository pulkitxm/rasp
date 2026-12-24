# Notes: formatter panics from the fuzz workflow

Choices made where the brief left one open:

- A block comment right before a union that takes several lines prints behind the first `|`, also in the few cases where prettier 3.10.3 puts it in front. Only the place of the `|` differs. DIVERGENCES.md has the entry.
- An ignored union member under a comment that moves above the `|` stays as written. Prettier formats it.
- A comment before the closing parenthesis of an `extends` type moves to the next branch, as it does without the parentheses. Prettier keeps it below the type.
- `a{}(){}` in SCSS is not valid Sass. rasp refuses the file and leaves it unchanged. Prettier prints it. The part of the fuzz input that panicked is in the fixtures as a valid file.
- A class without a name, such as `:red.-`, is a syntax error and the file stays as it is. Prettier prints it. The CSS parser stops the process on it, so rasp has to find it before it parses, and an at-rule in CSS or LESS with a broken `url(` and a `.-` behind it can be refused where main printed it.
- `calc(100% - 1.-5px)` in CSS, which is not valid, keeps its dot. Prettier drops it, and so did rasp.

Found on the way and not changed, main does the same:

- Two line comments around a closing parenthesis can end up on one line: `let v = a ? b : (c // a`, `) // b`, `;` prints `// a // b`. A directive in the second one stops working.
- `function f(// i`, `this: A)// prettier-ignore`, `: B {}` prints `// i` twice.
- A comment after an ignored member of a sequence expression in parentheses can print twice.
- `1e- c` in a CSS value, which is not valid, prints as `1 c` and loses `e-`.
- `url(data:image/svg+xml,<svg d=M5.-3z x>)` without quotes and with a space gets a space after the comma.
