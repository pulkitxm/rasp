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

## Faults and fixes

| Fault | Fix | Test |
| --- | --- | --- |
| macOS: the panic hook of ruff was set while other threads ran | `listen_for_panics` in rasp-ruff and in `src/fmt/mdx.rs`, called right after `crash::watch()` | `tests/audit_pages.rs`, which waits 50 ms where a file must be newer than a run |
| The ktlint step of a parent in the local Maven repository was missed, and a parent that is not there was named for Java only | `.pom` files are read as Maven files, and the missing parent is named for Kotlin too | `a_spotless_step_of_a_parent_in_the_local_maven_repository_is_followed` |
| From kotlin-wide: the notes about settings that rasp does not follow were shown on the first run only, a second run that used the cache was silent | The cache key asks for the notes again | `what_is_not_followed_is_told_on_every_run` |

## Tests that failed at some time

- `a_spotless_step_of_a_parent_in_the_local_maven_repository_is_followed`: failed on the way, on its second run. It showed the fault of
  the vanished notes above.
