/* block */ INSERT INTO t (a, b) VALUES (1, 'x'), (2, NULL);
UPDATE t SET a = 1, b = b + 1 WHERE id = 3; DELETE FROM t WHERE a BETWEEN 1 AND 2;
