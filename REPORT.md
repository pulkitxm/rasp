# The 1049 new rows of the weekly sweep, sorted

The sweep compared main (2a970346e) with the release 0.1.6 on 1195 projects and gave 1049 rows that no list knows, in 115 groups. This is what they are, which faults were in them, and how it was proved.

## How the rows were checked

- Every group of the brief was taken, largest first. For each project the commit of `eval/repos.toml` was cloned, and 0.1.6 (the file of the GitHub release) and main (built with the release profile of the sweep) ran next to each other with the commands of `eval/sweep.py`, with their own empty cache.
- A finding counts as lost when 0.1.6 gives (rule, path, line) more often than main, as `eval/gate.py` counts. Each lost finding was marked as moved (same rule and file, other line), still there (0.1.6 gave it twice) or gone. Only the ones that are gone can be a fault, and those were read in the file.
- A failure was run again with the tool itself (javac, RuboCop, oxlint, ShellCheck, buf, actionlint, ripgrep, clang-format, Go, CPython), to see whether the file or rasp is at fault.

## Faults and fixes

| Commit | Fault | Seen in | Test |
| --- | --- | --- | --- |
| 1 | `check` lost final-newline when a file has no last newline and the line before is blank, in patches and in files of blank lines only | HandBrake, webpack, scala, termux-packages, homebrew-core | `a_missing_last_newline_after_a_blank_line_is_reported` |
| 2 | `deadcode` took a folder named like a source file (`json.rs/`, `[id].ts/`) for a file and failed with exit 2 | kostya/benchmarks, meilisearch | `a_folder_named_like_a_file_is_no_unread_file` |
| 3 | `deadcode` read an import in an HTML comment of MDX as code and failed with exit 2 | riverpod | `an_import_in_an_html_comment_of_mdx_is_no_code` |
| 4 | `lint` skipped a PHP file that holds a NUL byte, so all findings of mago were lost in it | grpc | `php_with_other_bytes_keeps_its_findings` |
| 5 | `lint` failed on a video named `.ts`, which `check` and `fmt` leave out | SmartTube, Metrolist | `a_video_with_the_extension_of_typescript_is_not_source` |
