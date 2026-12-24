# Notes on the Java files of the wide sweep

Decisions of this lane, each made without asking:

- Checkstyle and PMD read every file as the newest Java. The level in `pom.xml` or `build.gradle` is not passed on: Checkstyle has no such setting, and one level for a project whose modules use several adds false errors. PMD runs again on a file only when its own error asks for an older Java or a preview feature.
- Both tools stay at the bundled versions, 14.5.0 and 7.30.0, which read every valid Java file of the sweep that reaches their parser, except for the files that PMD names.
- The 15 Java files that Checkstyle refuses in the sweep are not valid Java, and javac 21 refuses them too. They stay named as not checked, and `eval/wide.toml` lists their six repositories with the reason.
- A file on which the tool throws an error, or which the project's own Checkstyle configuration lets it skip, counts as not checked. The one case that cannot be seen is `javaParseExceptionSeverity` set to `ignore`, and the docs say so.
- `eval/wide.toml` is also added by other lanes. A merge keeps one copy of each entry.
- Commits carry the git identity of the machine they were made on, as the lane asks.
