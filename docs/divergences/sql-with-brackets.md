# A bracketed query after WITH does not stop LT08

sqruff 0.44.0 crashes in LT08 when the query after `WITH` is in brackets and
nothing follows it:

```sql
WITH a AS (SELECT 1 AS x)

(SELECT x FROM a)
```

rasp gives the rule only the opening bracket of that query, so the tables are
still checked and the file is linted and formatted.
