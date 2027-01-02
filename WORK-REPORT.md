# JSR5: check of the JavaScript and TypeScript rules from Biome and of the comment rules

In progress. 265 public projects are cloned, Biome 2.6.4 is set up beside them.

- no-comments: prose that only starts like a directive was kept, and comments that JavaScript tools read were reported. Repaired, tests not run yet.
- todo-comments: a marker deep in a long comment was shown on the first line of the comment, and only the first one. Repaired, tests not run yet.
