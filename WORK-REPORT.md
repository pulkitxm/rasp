# Java and Kotlin (tag L72)

Work in progress. This file is kept current until the branch is ready.

## What went in

| Branch | Commit | Result |
| --- | --- | --- |
| wip-land-63 (`land-63` does not exist yet), which contains main 0f7815811 | dd8ae613e | base |
| java-wide | 95f51f048 | no conflict |
| kotlin-wide | fe878973a | one file, four places |

## Conflicts and how both sides stay in force

`src/tools/project_formatter.rs`, four places, solved as both reports ask for:

- The state of a build is one `Lane` per language, from kotlin-wide. The formatter found in a parent pom of the local Maven
  repository (`published_parents`) and Prettier (`by_prettier`), both from java-wide, are applied to the Java lane.
- Prettier counts only where the Java lane has no formatter of its own.
- The reader of a ktlint step of Spotless recognised only files that end in `.xml`. Parents in the local Maven repository end in
  `.pom`, so the ktlint step of such a parent was missed. Neither branch could see this alone. Repaired, with a test.

Merge with main ca7944cbe (#1017), four files:

- `src/child.rs`: the signals that a parent ignores (`heeded`, `ignored`) from land-63 and `ignored_signals()` of main, which now
  reads the same list.
- `src/deadcode/python/deps.rs`: the check for too deep nesting stands before both the notebook reader and the module reader.
- `src/fmt/template.rs`: the test of land-63 and `follow_comment` of main both stay.
- `src/keep.rs`: main's `POINTER` and `is_pointer`, with `marked` of land-63, which takes four arguments.

## Faults and fixes

| Fault | Fix | Test |
| --- | --- | --- |
| macOS: the panic hook of ruff was set while other threads ran | `listen_for_panics` in rasp-ruff and in `src/fmt/mdx.rs`, called right after `crash::watch()` | `tests/audit_pages.rs`, which waits 50 ms where a file must be newer than a run |
| The ktlint step of a parent in the local Maven repository was missed, and a parent that is not there was named for Java only | `.pom` files are read as Maven files, and the missing parent is named for Kotlin too | `a_spotless_step_of_a_parent_in_the_local_maven_repository_is_followed` |
| From kotlin-wide: the notes about settings that rasp does not follow were shown on the first run only, a second run that used the cache was silent | The cache key asks for the notes again | `what_is_not_followed_is_told_on_every_run` |
| compose-rules: a build that adds its own step to Spotless (`addStep`, `diktat`, `prettier`) had its Kotlin files formatted with ktlint | The files stay as they are and a note names the step | `another_formatter_that_spotless_runs_keeps_the_kotlin_files` |
| compose-destinations, calcite: a raw string that ends in an empty line before `.trimIndent()` made rasp refuse the whole Kotlin file | ktlint drops that line and so changes the value. rasp keeps the line and formats the rest | `an_empty_line_at_the_end_of_a_raw_string_stays` |
| calcite, jmeter: the Checkstyle file was not found when a script sets `configDirectory` from a variable and names the file in it | `File(rootDir, ..)` in a variable, `configDirectory.get().file(..)` and `folder.resolve(..)` are read | `lint_finds_a_checkstyle_config_by_its_name_in_the_folder_that_the_build_sets` |
| hibernate-validator: Checkstyle rules among the resources of a module were not found, nor the suppressions beside them | They are looked for in `src/main/resources` of the modules that the pom names, when exactly one module has the file | `lint_finds_a_checkstyle_config_among_the_resources_of_a_module` |
| nacos, shiro: three settings started the official Checkstyle for every Java file: `SummaryJavadoc.period` set to nothing, the old names of tags (`PARAM_LITERAL`), `Checker.basedir` | Built in. Only a plain text comment filter together with `basedir` still needs the official tool | `crates/rasp-java/tests/projects.rs`, with findings of the official 14.5.0 and 11.0.0 |

## Tests that failed at some time

Three tests and one more from main failed on the unfinished merge of land-63 (dd8ae613e), not through this batch:

- `files_fixed_before_the_crash_are_still_counted` asked for `--fix-suggestions` alone, which only oxlint follows since main counts
  fixes truthfully. It now asks for `--fix` too, as its sentence about Python files needs.
- `a_refused_thread_is_named_by_a_daemon_and_by_what_asks_it` and `check_and_spell_name_the_threads_they_could_not_start` made
  threads fail with `RUST_MIN_STACK`. land-63 gives the threads that check files a stack of its own size, so nothing was refused any
  more and `rasp check` simply worked. They now run with a limit of one process, which refuses the threads in truth. The kernel does
  not hold root to that limit, so this part does nothing as root; it was run as another user.

- `a_spotless_step_of_a_parent_in_the_local_maven_repository_is_followed`: failed on the way, on its second run. It showed the fault of
  the vanished notes above.
