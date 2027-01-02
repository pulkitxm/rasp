# read-the-joined-release

This order is free as soon as origin/wip-join-everything-for-0-2-0 or origin/join-everything-for-0-2-0 exists; you must not be the session that joined it. Until then take another order and look again every 30 minutes.

Read the joined state as somebody who did not write it, with five helpers: (1) lint --fix, rules and type checks, (2) fmt in all languages, (3) cache, plan, watch, daemon, (4) settings, migration, hooks, translations, deploy, (5) docs, guides, schema, skills and MCP against the built program. First of all look where two branches meet: the same function changed twice, a setting that one branch renamed and another still reads, two tests that want different things, docs of something that stayed out.
Use the built program on at least 60 public projects: before (origin/main) and after, the same commands. Every difference is explained: wanted, or a fault.
Repairs as commits of your own with a test on your branch. Verdict in the first line: may 0.2.0 go out, and what must be in before.
