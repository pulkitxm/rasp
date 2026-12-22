# ClickHouse engines and types keep their case

ClickHouse reads the names of engines and types letter by letter, but CP01 of
sqruff 0.44.0 treats some of them as keywords. It turns `ENGINE = MySQL(...)`
into `ENGINE = MYSQL(...)` and `Tuple(Int8, Int8)` into `TUPLE(Int8, Int8)`,
which ClickHouse does not know. rasp leaves these names alone.
