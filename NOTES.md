# Notes on the comments around unions and in SCSS at-rules

Choices made while fixing what the fuzz run found:

- Where Prettier 3.10.3 needs two runs to settle, rasp prints the result of the second run at once, unless that result loses the order of the comments or changes the type. Those cases are in DIVERGENCES.md.
- The Formatters job runs on pull requests for the languages that these crates format, ten minutes each. The jobs for C, Python and SQL stay on the schedule.
- The fuzz test fails when rasp cannot read the JavaScript or TypeScript that it would write. For CSS, Svelte and Astro this is no failure: their parsers accept some broken files once, and leaving such a file as it is is right.
- The fuzz test also fails when a comment is printed twice. This takes the place of a check in debug builds that compared two views of the comments before a union. Those views choose the layout only, and they may differ when an operator has printed a comment already.
- Main holds rules for comments between a method name and its parameters. They are not part of this change.

Known limits:

- A comment of several lines on its own lines between a method name and `(` moves behind the method. The comment then stands above the next member. Prettier does the same for methods of objects and abstract methods, but not for other methods of a class.
- In `T extends // a`, `U // b`, the second comment moves behind the `?`. Prettier joins both into one.
- A comment between `new` and `()` of a constructor type in a union moves behind that member.
- An optional tuple element such as `[(X /* two lines */)?]` is refused and stays as written, because the text of Prettier for it is not valid.
- The same goes for a comment of several lines at the end of the parentheses around the return type of an arrow function, as in `(): (X | Y /* two lines */) => 1`, because no line break may stand before the `=>`.
- Of 32,000 random types with many comments each, 27 print like Prettier before this change and no longer do. All of them have several comments around one parenthesis or bracket, or an ignore comment.
- An ignore comment between `export default` and the decorators of a class is kept, but the class is formatted all the same. Main does this too.
- An ignored `await using  as X`, with `using` as the name of a variable, is refused and stays as written.
- An ignored `let  .a` in the head of a loop keeps its parentheses, although Prettier removes them. TypeScript cannot read the loop without them.
- The search for the dialect of an SQL file and for `<template` in a JavaScript file still reads `/*/` as a whole comment. Neither rewrites the comment.
- An ignore comment in front of the body of a label (`l: /* prettier-ignore */ foo( 1,2)`) or of the first item of a sequence in parentheses (`x = ((/* prettier-ignore */ a  +b), c)`) is kept, but the code behind it is formatted.
- `for ((let).a;;)` without an ignore comment loses its parentheses, as in Prettier. JavaScript reads the result, TypeScript does not.
- Some words that are names in TypeScript only by context, such as `l: (namespace as A)`, are refused and stay as written.
- TypeScript goes on behind some errors while it reads type arguments. rasp does not follow all of that inside of brackets, templates and function bodies. `test((a < b), () => { if (c > (d || e)) f(); })` and `f((a < b), [c() > (d || e)])` lose the parentheses of `a < b`, as in Prettier, and TypeScript rejects the result. The same goes for `f((a < b), (c > (d || e)) as T)`, for a `<<` in place of the `<`, for some comparisons of comparisons, such as `a < (b, c) < (d() > (e || g))`, for `import.meta`, `<T>b` or `(b, c).d` in front of the `>`, and for the head of a Svelte block such as `{#if (a < b, c > (d || e))}`. Main does this too, and in more cases.
- `f((a < b), c > /* prettier-ignore */ (d).e)` still turns into one call with type arguments, as in main and with Prettier. The ignore comment keeps parentheses that rasp does not look for there.
- For the same rule rasp reads at most 256 expressions behind a `<`. In a list with about a hundred comparisons or hundreds of values in front of the `>`, the first comparisons can lose their parentheses. Main never keeps them.
- `f((a < b), c > d)` with a comment on its own line next to the `>` is refused and stays as written. Main does this too.
- An ignore comment behind a type of one member in parentheses (`X | (& A /* prettier-ignore */)`) together with more comments on lines of their own can print behind another type, or the member in front of it is formatted. No comment is lost and no type changes its meaning. Examples are `(X | (& A⏎/* prettier-ignore */))[/* a comment of several lines */ B]` and `X | (& (& A // k⏎) /* prettier-ignore */⏎/* c */) | Z`. Main keeps these two in place, but does the same with simpler ones, such as `(X | A⏎/* prettier-ignore */)[B]`.
- In `A & (/* a */ /** @type {X} */ B | C)`, rasp prints `/* a */` in front of the `&` and Prettier prints it inside the parentheses. Main prints it in front of the `&` too.
