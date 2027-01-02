# Part dart: rasp lint against dart analyze (Dart 3.14.5)

Binary /home/user/work/bin/rasp, except freezed and dart-sass: only run with the released 0.1.10. No fault found with real dart.

| project | Dart files | findings dart | rasp | cold, warm, subfolder, one file | planted = found | faults |
|---|---|---|---|---|---|---|
| shelf | 105 | 0 | 0 | same | 18 = 18, fixed one by one: same | none |
| melos | 133 | 1 | 1 | same | 16 = 16, fixed one by one: same | none |
| json_serializable.dart | 182 | 0 | 0 | same | 14 = 14, fixed one by one: same | none |
| dart_style | 104 | 0 | 0 | same | 14 = 14, fixed one by one: same | none |
| core | 358 | 0 | 0 | same | 15 = 15, fixed one by one: same | none |
| mason | 165 | 0 | 0 | same | 25 = 25, fixed one by one: same | none |
| dio | 161 | 459 | 458 | same | 22 = 22, fixed one by one: same | none |
| pub | 552 | 0 | 0 | same | 20 = 20, fixed one by one: same | none |
| very_good_cli | 213 | 0 | 0 | same | 13 = 13, fixed one by one: same | none |
| provider | 56 | 7103 | 7102 | same | 13 = 13, fixed one by one: same | none |
| http | 355 | 3359 | 3357 | same | 12 = 12, fixed one by one: same | none |
| build | 812 | 0 | 0 | same | 12 = 12, fixed one by one: same | none |
| tools | 1087 | 0 | 0 | same | 32 = 32, fixed one by one: same | none |
| mockito | 29 | 2599 | 2598 | same | 10 = 10, fixed one by one: same | none |
| web | 380 | 0 | 0 | same | 12 = 12, fixed one by one: same | none |
| ecosystem | 122 | 0 | 0 | same | 20 = 20, fixed one by one: same | none |
| leak_tracker | 78 | 538 | 534 | same | 10 = 10, fixed one by one: same | none |
| bloc | 581 | 19734 | 19701 | same | 22 = 22, fixed one by one: same | none |
| freezed | 119 | 4233 | 4233 | same | 10 = 10 | none |
| dart-sass | 430 | 848 | 848 | same | 10 = 10 | none |

Every difference in the counts is `include_file_not_found` of a lint package that is not installed: rasp says it once as a warning (documented), not as findings.
Files that analysis_options.yaml excludes are named as left out (mason 60, very_good_cli 40, bloc 43, build 9, tools 9, http 5, provider 2).

Made-up cases (edge.py, 41 comparisons, 38 the same, three differ by design): error through an edit of another package, ignored/downgraded errors, nested options, several includes, missing .g.dart, part files, ignore comments, SDK newer/older, language version comments, Flutter without its SDK (errors, never clean), package without pub get, odd names, CRLF, BOM, broken pubspec and options.
By design: --changed also checks the files that depend on a changed one; --affected knows no pub workspaces and says so with exit 2; files that git ignores are not checked.
Tool failing (tool.py): exit 1/3/64/255, killed, killed in the middle, analysis server killed in the middle (retried, full result), garbage, truncated, not executable, missing: never clean. See the open point below for exit 0 without output.
Limits (limits.py): dio, core, provider with memory 200 to 15 MiB per file: full result or exit 2 with the files named. Watch: an edit of a.dart shows and removes the error in b.dart. 10 output formats carry the finding.

Sum: 20 projects, 6022 Dart files, 320 errors planted, 320 found. No commit for Dart, so no test was added.

Open point (tool.py, "stderr exception exit 0"): a fake dart that prints only "Unhandled exception: boom" on stderr and exits 0 gives "clean", exit 0. Not seen with the real dart (it exits 4 when its server is killed). Reproduce: RASP_DART=<script with `echo 'Unhandled exception: boom' >&2; exit 0`> rasp lint.
Not run: --staged, the daemon, Windows and macOS, Flutter with its SDK, drift, the split of very long argument lists with the real dart.
