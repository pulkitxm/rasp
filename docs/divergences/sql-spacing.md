# SQL text that a space would change keeps its spacing

LT01 of sqruff 0.44.0 puts spaces around and between operator characters even
where they are part of a name or a value, takes a word apart from a quote or a
number next to it, and removes spaces where that makes another operator or
another word:

```sql
SET path = s3a://bucket/path-to/data;
CREATE USER 'a'@'localhost' IDENTIFIED BY 'b';
SELECT 'abc' ^@ 'a';
SELECT ~ ~5;
SELECT x'00ff' FROM t;
SELECT a MULTISET EXCEPT b FROM t;
DELIMITER ;
```

sqruff writes `s3a: / / bucket / path - to / data`, `'a' @ 'localhost'`,
`^ @'a'`, `~~5`, `x '00ff'`, `MULTISETEXCEPT` and `DELIMITER;`, which is another
setting, an account name some servers refuse, a syntax error, another operator,
a column with an alias, an unknown word and a command without its argument.
rasp neither reports nor fixes a space where the fix would join two words, take
a word apart from the number or the quote it belongs to, or change such an `@`
or two operator characters. The same goes for everything inside the `SET`
statements of Spark and Databricks and the script bodies of Exasol.
