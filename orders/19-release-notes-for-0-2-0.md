# release-notes-for-0-2-0

Base: origin/settings-with-all-reviews. Write the notes of 0.2.0 into RELEASE-0.2.0.md on your branch, for people who use rasp and have not followed the work. Source: git log v0.1.10.. of origin/check-the-new-base and the join-*-for-0-2-0 branches, the section "release notes" in each WORK-REPORT.md, and the docs.

1. First what a user must do: what changed in rasp.toml, which old files are read no longer, which command takes them over, what ends with another exit code, what a CI job notices. Every step tried on ten public projects that go from 0.1.10 to the new state.
2. Then what is new, in the order of use, one short true example each, from a real run.
3. Then what was repaired, grouped: lost text, wrong cached, green although broken, fixes.
4. Known limits with the way around. Nothing about work that stayed out.
Plain words, short sentences, rasp is the subject, no praise, no numbers without a run, never the em-dash. Keep it current every two hours while the join branches move, and mark each sentence whose branch is not in yet.
