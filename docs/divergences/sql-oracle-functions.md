# LT06 leaves Oracle functions alone

In the Oracle dialect sqruff 0.44.0 gives function names a kind of their own,
and LT06 crashes on every call, such as `SELECT MAX(a) FROM t`. rasp skips LT06
for a call the rule cannot read, so the other rules still run.
