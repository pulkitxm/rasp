# Parity with clang-format

Reference tool: clang-format 23.1.8, the version rasp downloads today. Formatting has to be byte-identical.

## Status on 2026-12-22

| Measure | Value |
| --- | --- |
| Files compared | 0 |
| Identical | 0 |
| Different | 0 |
| Speed against clang-format | not measured |
| Size added to the binary | not measured |

The crate is not used by any rasp command.

## Done

- The shared core: token kinds, style options, token and line model, pass driver, layout state.

## Next

- Port the lexer, the line parser, the annotator, the indenter, the whitespace manager, the passes and the style loader.
- Collect at least 2,000 files from at least 20 public repositories at pinned commits, with the style files those projects use.
- Compare every file with clang-format and list the causes of differences here.
