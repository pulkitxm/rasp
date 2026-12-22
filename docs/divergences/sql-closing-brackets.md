# LT07 reports every closing bracket

When several tables of one `WITH` clause close on the line of their last
column, sqruff reports one of them, and which one changes from run to run:

```sql
WITH a AS (
    SELECT 1 AS x),

b AS (
    SELECT 2 AS x)

SELECT x FROM a
```

rasp reports all of them, here on lines 2 and 5. `rasp fmt` and
`rasp lint --fix` correct all of them, as sqruff does.
