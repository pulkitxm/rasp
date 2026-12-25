# Notes on files with more than one hard link

The docs say how each kind of file is written: `site/src/pages/docs/overview.astro`, section "How rasp writes a file". This page holds the choices behind it.

## Choices

- A file with one link still gets a new file that is swapped in. A file with more than one link is opened once and written in place, because only that keeps the inode, and with it every name, the owner, the mode, the extended attributes and the ACLs.
- Before the first byte is written, the old text is saved and synced in a private copy. If the write fails, the old text is put back. If that fails too, or another program wrote at the same moment, the copy stays and rasp names it. rasp never deletes such a copy by itself, also not in a later run.
- When a run writes a file through several of its names, all of these names must ask for the same text. If they do not, the file is left alone and named, and its findings stay. A name that the run excludes has no say.
- When nested `rasp.toml` files make rasp run ruff more than once, the runs do not know each other. rasp first runs them for the shared files without writing, compares what they would write, and then writes only what all names agree on.
- That first look prints the warnings of ruff, and the real run does not repeat them. It is skipped when no run can write, for example for a plain `rasp lint`.
- `rasp deadcode --fix` does not fix a crate or package it could not read in full. The files of such a crate still count as names, so a manifest it shares with another project is left alone.
- External linters (SwiftLint, RuboCop, ktlint, mago, dart, sqruff) do not tell whether a name has nothing to fix or was not looked at. There, a fix that any name asks for is written. Fixes of different lines are joined. When two names want to change the same lines, the first fix is written and the other one is named.
- SwiftLint replaces files by itself, so linked Swift files are fixed on a hidden copy and rasp writes the result.
- A Rust file whose names belong to two Cargo workspaces is not fixed by Clippy, because a fix that is right in one workspace can break the other. The findings are still reported.
- Cache outputs of `rasp run` get a file of their own. Writing them in place would change the files that the other names belong to.
- Setuid, setgid and file capabilities are lost by any write on Linux, so they are put back afterwards. This is tried on the private copy first, and if it does not work there, the file is not touched.

## Known limits

- When the git folder cannot hold the copy of the old text and `.gitignore` leaves out `*.old` or `.*`, `rasp lint` does not see a copy that a killed run left beside the file.
- Two engines that each fix another name of the same file (`a.py` and `a.js`) do not see each other. The second one finds the file changed and leaves it alone or merges its fix by lines.
- On Linux and macOS another program can write in the short time between the last check and the write. rasp reads the file again afterwards and keeps the old text when it is not what was written. On Windows the file is closed to other writers.
- A reader can see a half-written text while a linked file is written. With one link this cannot happen.
- A run that is killed during a SwiftLint fix can leave a hidden `.rasp-*.swift` copy behind.
- Formatted texts of linked files are held in memory until all files are read.
