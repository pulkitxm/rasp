# Notes on merging main into java-ready

main and this branch both changed how rasp handles Java. main made every missing program an error and hardened the runs of the official Java tools. This branch compiles the formatter and the rules of Checkstyle and PMD into rasp. These are the choices made where the two met.

## Behavior

- Formatting Java, and linting it with rules that rasp has, needs no Java. The official Checkstyle or PMD runs only when the rules file of the project has something that rasp lacks. That run has every fix from main: retries at older Java levels, files split away from a crash, reports read as XML, English messages and odd file names.
- When a rules file needs the official tool and Java is not installed, rasp names Java, counts the Java files as unchecked and exits 2. The branch used to warn only.
- A Java file that the built-in rules cannot read is named and makes the run incomplete, exit 2, as on main.
- main could lint Java that is only valid at an older level, such as `enum` as a name. The built-in parser reads the newest Java only, so a file that it refuses and that has such a word where a name stands goes to the official tool when Java is there. The other files keep the built-in findings, except with `JavadocPackage`, which looks at whole folders. A file with a Unicode escape in its code or a 0x1A at its end goes there too. Without Java, or when the official tool cannot run, which is a warning, the file is named and the run is incomplete.
- The built-in `MultipleStringLiterals` now counts text blocks, as Checkstyle does. A test from main showed the difference.
- The formatter keeps the name `google-java-format` in `[fmt] off`, because main documents it. The name `java` from this branch is gone.
- `[fmt.java] runtime` and the variables `RASP_GOOGLE_JAVA_FORMAT` and `RASP_GOOGLE_JAVA_FORMAT_JAR` are gone, because nothing is left for them to choose.
- `rasp init` names Java for `.java` files only when the rules file needs it, and then downloads the official linter ahead, as on main.

## Smaller choices

- An unused import with a comment inside it (`import a./* c */B;`) is refused by name, like a used one. google-java-format removes such an import together with its comment.
- `rasp init` looks only at the rules files of the root to decide whether to fetch Checkstyle or PMD. A nested rules file fetches them on the first lint.

## Tests

- `tests/fmt_java_batches.rs` is removed: it tested how files are split over runs of the google-java-format program, which rasp no longer starts. The batches of ktlint and dart are still tested in `tests/fmt_stuck_file.rs` and `tests/child_limits.rs`.
- `tests/format_parity.rs` is removed: the only formatter left in it was google-java-format. `tests/java_format_parity.rs` compares the built-in formatter with the official one.
- The Java lint tests from main run on both routes where both can be taken: the built-in rules without Java, and the official tool with a rules file that forces it. The tests without Java also hide the Java on `PATH`.

## Licenses

- `packaging/licenses/components.toml` lists google-java-format, PMD, commonmark-java and the Unicode data for `crates/rasp-java`. The Unicode version, 16.0.0, comes from comparing the tables with the assignments of each version. No upstream commit ids are recorded.
- `crates/rasp-java/tests/notices.rs` reads the license texts from `THIRD-PARTY-LICENSES.txt` and the acknowledgement from `licenses.json`, because the licenses page of main is made from them.

## Second merge of main

- The Rust, Swift, Dockerfile and workflow tools that main rewrote stay as on main. The Java parts stay as on this branch.
- `a_killed_download_goes_on_where_it_stopped` downloads ktlint now. It used google-java-format, which rasp no longer downloads.
