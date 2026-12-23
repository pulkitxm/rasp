-- head
with recent as (select u.id, count(*) as n from users u left join orders o on o.user_id = u.id where o.at > now() - interval '7 days' group by 1 having count(*) > 2)
SELECT DISTINCT r.id, CASE WHEN n > 3 THEN 'a''b' ELSE "Col" END AS kind, sum(x) OVER (PARTITION BY y ORDER BY z DESC ROWS BETWEEN 1 PRECEDING AND CURRENT ROW), -- tail
  coalesce(a, b)::text, -1 + 2.50 * (3 - 4) FROM recent r, lateral f(r.id) WHERE a IN (1, 2) AND b NOT LIKE '%x' AND EXISTS (SELECT 1) OR c IS NOT NULL
UNION ALL SELECT 1, 2 ORDER BY 1 LIMIT 10 OFFSET 5;
/* block */ INSERT INTO t (a, b) VALUES (1, 'x'), (2, NULL) ON CONFLICT DO NOTHING;
UPDATE t SET a = 1, b = b + 1 WHERE id = 3; DELETE FROM t WHERE a BETWEEN 1 AND 2;
CREATE TABLE IF NOT EXISTS t (id BIGINT PRIMARY KEY, name VARCHAR(10) NOT NULL DEFAULT 'x', CONSTRAINT fk FOREIGN KEY (a) REFERENCES b (id));
