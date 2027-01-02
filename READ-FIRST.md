# Findings of an independent reader, to be repaired before 0.1.11

For the session that works on this branch. Found by reading only, 9d9436e11: prove each one first. 1 is a blocker of the release. Repair them right on this branch, push wip after each one, then delete this file and finish with your report and its READY line within an hour; go on with what is left afterwards on <your branch>-next.

1. Healthy TypeScript is refused, in every project (81cd3bbc7, crates/rasp-oxc-formatter/src/unread.rs:50-59, 68). Without semicolons:

       class Color {
         static readonly ALL = ["red"] as const

         private constructor() {}
       }

   wrong_word_before passes over `private`, walks across the line break into the member before it and finds `const`. `x = opts.in` before `private constructor` fails in the same way. Look only at source[method.span.start..key] inside of visit_method_definition, and pass over comments there, because `in /* x */ constructor() {}` still loses `in`. Put the input above into COMPLETE. Then run rasp fmt over a few thousand public TypeScript files without semicolons: none may be refused that 0.1.10 formats.
2. 9d9436e11 is not taken: cde42cfef (text-kept-in-0-1-11) repairs the same place better. Take your commit out again and keep its test; two inputs of tests/fmt_biome_style_comments.rs (`import type /* c */ { A }`, `import type { A } /* c */`) are formatted and kept there, not refused.
3. srcset (attribute.rs:487-491): 12345678901234567w changes its digits and 1e-400x becomes 0x. Keep the list as written when a number does not come back the same.
4. HTML (tag.rs:195): an ignored `<!--[if IE]><!--!>` with text glued to it leaves a stray `<`; the end of ConditionalStart is still measured by the printed mark. Measure from condition.end + 2.

Right according to the reader: the selector in CSS, the await block of Svelte, `&#10;` in Markdown, the `@` of Handlebars, `%%` in YAML, the conditional comment between words, TS1047 and TS1248.
