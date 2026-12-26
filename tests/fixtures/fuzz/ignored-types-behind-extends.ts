type A1 = B extends ((
  q: /* prettier-ignore */ <T extends X extends Y ? 1 : 2>() => D,
) => E)
  ? 1
  : 2;
type A2 = B extends ((
  this: /* prettier-ignore */ <T extends X extends Y ? 1 : 2>() => D,
) => E)
  ? 1
  : 2;
type A3 =
  B extends /* prettier-ignore */ ((this: <T extends X extends Y ? 1 : 2>() => D) => E)
    ? 1
    : 2;
type A4 =
  B extends /* prettier-ignore */ (<T extends X extends Y ? 1 : 2>() => D)
    ? 1
    : 2;
type A5 = B extends /* prettier-ignore */ (() => A | infer U extends X) ? 1 : 2;
type A6 = B extends /* prettier-ignore */ (() => keyof infer U extends X)
  ? 1
  : 2;
type A7 = B extends (() => /* prettier-ignore */ keyof infer U extends X)
  ? 1
  : 2;
type A8 = B extends infer V extends (() => infer U extends X) ? C : D;
type A9 = B extends infer V extends (<T = X extends Y ? 1 : 2>() => B) ? C : D;
type B1 = B extends infer V extends ((a: X extends Y ? 1 : 2) => B) ? C : D;
type B2 = B extends infer V extends (abstract new (a: X extends Y ? 1 : 2) => B)
  ? C
  : D;
type B3 = B extends (() => infer V extends ((a: X extends Y ? 1 : 2) => B))
  ? C
  : D;
type B4 = B extends infer V extends ((a: X extends Y ? 1 : 2) => B) ? C : D;
type B5 = B extends infer V extends ((
  a: /* prettier-ignore */ <T extends X extends Y ? 1 : 2>() => D,
) => B)
  ? C
  : D;
type B6 = B extends /* prettier-ignore */ (() => A & infer U extends X) ? 1 : 2;
type B7 = B extends (() => /* prettier-ignore */ A | infer U extends X) ? 1 : 2;
type B8 =
  B extends /* prettier-ignore */ (() => () => A | keyof infer U extends X)
    ? 1
    : 2;
