type A1 = Q | // k
(/* j */ B | C);
type A2 = Q | // k
(/* prettier-ignore */ B   |   C);
type A3 = Q | (R | // k
(/* j */ B | C));
type A4 = Q | /* k */
(/* j */ B | C) | D;
type A5 = Q |
// k
(/* j */ B | C);
type A6 = Q |
/* k */
(/* j */ B | C);
type A7 = Q |
/* k */ (/* j */ B | C);
type A8 = Q | // k
/* i */ (/* j */ B | C);
type A9 = Q | (// y
 /* k */ A | B);
type B1 = Q | // k
(// y
 /* k */ A | B);
type B2 = Q |
// k
(// y
 /* k */ A | B);
type B3 = Q | // k
(/* j */
A | B);
type B4 = Q | // k
/* i */ (A | B);
