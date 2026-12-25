# Notes on merging main into linear-time-2

Choices made where both sides had changed the same code.

- **Python files.** Main's session, surveys and whole-run memory stay. The hand-over of found files that this branch had built is gone, because the session does the same work. Lint and format keep separate cache files, so a whole run and a run on one named file share what `rasp fmt` knows, and the two commands never write the same file.
- **Markdown named as Python.** `rasp fmt --extension md:python page.md` still reports a page that is not valid Python. Main's session had left it out.
- **A folder named like a Markdown file.** Main's rule stays: the files in it are formatted, with its own settings, and a folder that cannot be read is named and makes the run fail.
- **Whole-run memory under a memory limit.** When there is no room for the smallest thread stack, a run is neither remembered nor answered from memory, so a refused file is named every time.
- **Cached formatters.** Results of the built-in gofmt and SQL formatters are cached by content and settings. Terraform and Buf are not, because main formats them inside the process. The tests that ran an outside `terraform` are gone with it.
- **Files that need formatting are cached.** A second `rasp fmt --check` counts them without formatting again, and formats again only to show or write a change.
- **Counts of changed lines.** One counter, `rasp-diff`, serves the summary and the diff. It gives the same counts as the `similar` crate.
- **Names that are not valid UTF-8.** An outside tool that cannot take such a name gets the other files, and the file is named. Checkstyle and PMD keep main's stricter report, which is a failure.
- **License notices.** The vendored Markdown parser and the port of `similar` are now components of their own in `packaging/licenses/components.toml`, and each crate holds the notice it needs.
