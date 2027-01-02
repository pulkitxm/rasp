# Review of rasp fmt and the Swift linter (RFM1)

DRAFT. The branch stands on settings-with-review (de3b7e760). The hashes in the task are from before a rebase and are no longer on GitHub; each repair is named by its title and by its hash on wip-review-one-settings-file.

## Verdict

VERDICT

## The eight repairs

All eight were taken out at once in a second worktree, with their tests left in place.

| Repair | Test without the repair | Result |
| --- | --- | --- |
| 5607674b Leave scripts for Python 2 and TypeScript to their own language | fails | Right. The neighbour pypy2 was missing; repaired here. `pypy` alone stays Python 3, like `python`, because it is either. |
| 280ef68c Count a line end of Windows once in Swift | fails | Right. Also tried with CR alone, a byte mark and a first line `#!`: the same lines and columns. |
| efec59a0 Follow enabled = false and max_size for every formatter | fails | Right for `enabled`, in 23 languages, as files, as a folder, through a link, from a subfolder and piped. `max_size` did not reach Python; repaired here. |
| 638aea01 Follow max_size for piped text | fails | Covered only what rasp formats itself. For Swift, Go, Rust, shell, Java, Kotlin, Ruby, PHP, Terraform, SQL, Dart, Protobuf and C the size of the file on disk counted; repaired here. |
| f5d6cf28 Look up what the formatter wrote in one step | PASSES | The repair is right, its test noticed nothing; repaired here. |
| 214d1f2b Report a brace on its own line when it has room above | fails | Two faults, both repaired here: silent behind `else` and below an attribute, and a finding against what rasp fmt writes in a project with tabs. |
| 26970399 Keep the Prettier config beside the style of Biome | fails | Right. Also for YAML and HTML, piped and as files. |
| a13d7746 Say what whole_components does when it stands alone | text only | The sentence did not say it; repaired here. |
