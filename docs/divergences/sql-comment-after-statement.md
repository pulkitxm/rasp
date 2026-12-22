# SQL: a comment after a long statement stays behind it

When a line with a comment at its end is longer than `max_line_length`, sqruff 0.44.0 moves the comment above the line. After a finished statement that puts the comment in front of the statement it follows. Migrations of drizzle are split at the comment `--> statement-breakpoint`, so statements that ran one by one then run together.

With the source:

```sql
CREATE UNIQUE INDEX groups_external_id ON groups (external_id);--> statement-breakpoint
CREATE UNIQUE INDEX users_external_id ON users (external_id);
```

sqruff prints:

```sql
--> statement-breakpoint
CREATE UNIQUE INDEX groups_external_id ON groups (external_id);
CREATE UNIQUE INDEX users_external_id ON users (external_id);
```

rasp leaves such a comment where it is, in `rasp fmt` and in `rasp lint --fix`. The long line is still reported as `LT05`. Comments inside a statement move as in sqruff.
