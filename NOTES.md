# Notes on the Java files of the wide sweep

Decisions of this lane, each made without asking:

- Checkstyle and PMD read every file as the newest Java. The level in `pom.xml` or `build.gradle` is not passed on: Checkstyle has no such setting, and one level for a project whose modules use several adds false errors. PMD runs again on a file only when its own error asks for an older Java or a preview feature.
- Both tools stay at the bundled versions, 14.5.0 and 7.30.0, which read every valid Java file of the sweep that reaches their parser, except for the files that PMD names.
- The 15 Java files that Checkstyle refuses in the sweep are not valid Java, and javac 21 refuses them too. They stay named as not checked, and `eval/wide.toml` lists their six repositories with the reason.
- A file on which the tool throws an error, or which the project's own Checkstyle configuration lets it skip, counts as not checked. A configuration that hides the exception itself, with `javaParseExceptionSeverity` set to `ignore` or a suppression that matches the file, cannot be seen, and the docs say so.
- Checkstyle and PMD pass over a file they cannot find, and only PMD says so. rasp compares the files in the Checkstyle report with those it asked for, and names the rest. A file that still exists and has a plain ASCII name is not named, because Java can open it and so the configuration left it out. For any other name rasp asks Checkstyle with an empty configuration whether it sees the file.
- On Linux, Java runs in the locale `C.UTF-8` wherever it is installed. A name such as `en_US.UTF-8` says nothing about whether that locale exists, and without it Java cannot open a file with an accent in its name.
- The four lints that clippy 1.101 adds are followed with the same commit as on the other branches, because the format and lint job fails on main without it.
- A PMD rule that cannot run is a `pmd/config` warning on the ruleset, as an old Checkstyle rule is a `checkstyle/config` warning. Before, one such rule ended the whole run.
- `eval/wide.toml` lists the 15 Java files by name with the message of Checkstyle, so another failure in the same repository is still shown. In bat, `go vet` and `cargo clippy` fail too, which is not about Java and stays visible.
- Commits carry the git identity of the machine they were made on, as the lane asks.

Known and left as they are, because they are not about Java syntax and are the same in release 0.1.6 unless noted:

- Checkstyle writes a control character in a message as `#x9;` in its XML report, which looks like the same text written out. rasp reads it as the character. A message that quotes the text `#x9;` therefore shows a tab. New with the XML report, and only the message is affected.
- A `pom.xml` or Checkstyle configuration that is not UTF-8 is passed over, and Google style is used without a word.
- `JavadocPackage` is reported once for each batch of 256 files instead of once for each folder.
- A Java that is installed but cannot start is called not installed.
- A configuration file that does not exist is not named in the error.
- A file that cannot be parsed and has a line feed or a backslash in its name stops Checkstyle for the whole run, which says so.
