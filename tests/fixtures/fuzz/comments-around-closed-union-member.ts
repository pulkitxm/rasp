type A = (Q
// j
) | /* prettier-ignore */ (
/* k */ B   |   C);
type B = (Q | R
// j
) | /* i */ (
/* k */ B | C);
type C = (Q | (R // a
) | /* b */ (
/* c */ S | T)) & U;
type D = (Q
// j
) | /* i */
B;
type E = (Q
// j
) | // i
B;
