type A1 = Q | /* k */
(/* prettier-ignore */ (B   |   C));
type A2 = Q | // k
(/* j */ (B   |   C));
type A3 = Q | /* k */
(/* j */ (B   |   C));
type A4 = Q
// j
| /* prettier-ignore */ (
/* k */ B   |   C);
type A5 = Q
/* j */
| /* i */ (
/* k */ B   |   C);
type A6 = Q
// j
| /* i */
B;
type A7 = Q
// j
| // k
B;
type A8 = Q | ( // x
 ( /* k */ B | C));
type A9 = Q
// j
| // k
(/* l */ B | C) | D;
type B1 = Q /* j */ | /* i */
 B;
type B2 = Q // j
| /* i */
 B;
