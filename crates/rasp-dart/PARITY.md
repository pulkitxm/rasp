# Dart parity

Updated: 2026-12-22

The reference is `dart format` and `dart analyze` from Dart SDK 3.14.4, which contains dart_style 3.1.14.

## Formatter

Complete, and used by `rasp fmt`. The Dart SDK is no longer needed to format.

|                              |                                     |
| ---------------------------- | ----------------------------------- |
| Files compared               | 32,872                              |
| Identical                    | 32,849                              |
| Different                    | 1 (bug of the reference, see below) |
| Left unchanged by both tools | 22                                  |

The files are the Flutter repository at commit `fd84ba6db81a704a5cc59ea539c3ecc244c930b3` (release 3.50.4) and 287 packages from pub.dev at pinned versions. Each file is formatted with the `analysis_options.yaml` of its own project and with the language version of its own package. The packages come from the pub.dev archives, not from GitHub, because the test machine cannot clone other repositories. An archive is the published source of one version, so it is pinned.

Every output is also formatted a second time. All 32,849 files stay as they are.

The 5,411 inputs of the dart_style test suite are compared as well, at five settings: language version 2.19 with width 40, 3.6 with width 80, 3.7 with width 40, 3.10 with width 60 and preserved trailing commas, and 3.14 with width 40. `tests/dart_parity.rs` runs this comparison.

### Differences

| Files | Cause                                                                                                                                                                       |
| ----- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 1     | The SDK binary indents a comment wrongly when it is before a cascade section that contains `!`. dart_style 3.1.14 from pub.dev gives the same output as rasp.               |
| 7     | Syntax errors. Both tools report them and leave the file alone.                                                                                                             |
| 15    | Templates in jaspr_cli whose `analysis_options.yaml` is not valid YAML. `dart format` stops with an exception. rasp names the invalid file and leaves the Dart files alone. |

The different file is `test/sentry_client_test.dart` of sentry 10.9.0. An example of the input:

```dart
f() => event
  ..tags!.addAll({'theme': 'material'})
  // comment
  ..extra!['host'] = '0.0.0.1'
  ..modules!.addAll({'core': '1.0'});
```

### Where rasp differs on purpose

- `dart format` is not stable on some of the dart_style test inputs: a second run changes its own output. rasp repeats the formatting until nothing changes and writes that result. The comparison on the test inputs repeats `dart format` in the same way.
- In the short style (language version 3.6 and earlier) `dart format` moves code into a comment for `(int value, // comment` followed by a line break and `String label) x;`. The code is lost. rasp leaves the file as it was and reports it.
- `dart format` can run for minutes on very deeply nested code. rasp stops at the time limit from `[limits]`, leaves the file as it was and reports it.
- When `package_config.json` or `analysis_options.yaml` exists and cannot be read, rasp reports that and leaves the files alone. It does not guess the style.

After each run rasp parses its output again and compares the tokens, the syntax tree and the comments with the input. If one of them differs, the file is left as it was.

### Speed

Wall time on the same files, 4 cores, no other work on the machine. rasp-dart runs on one thread here. `rasp fmt` uses all cores.

| Files                                | `dart format` | rasp-dart |
| ------------------------------------ | ------------- | --------- |
| Flutter framework, 2,899 files       | 34.4 s        | 8.4 s     |
| pub.dev packages p to r, 3,005 files | 31.5 s        | 10.2 s    |

### Size

The formatter adds 0.95 MB to a stripped release binary that already contains the JSON, YAML, URL and regex crates. The lint rules add 0.09 MB.

## Lints

In progress, not used by `rasp lint` yet. The target is the part of the recommended set (`package:flutter_lints`, which includes `package:lints`) that can be decided from the syntax of one file.

## Next

- Finish the lint rules and use them in `rasp lint` when no Dart SDK is installed.
