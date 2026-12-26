type Z = A extends [infer U extends ((a: X extends Y ? 1 : 2) => D)] ? C : D;
type Z = A extends infer U extends ((a: X extends Y ? 1 : 2) => D) ? C : D;
type Z = A extends P<infer U extends ((a: X extends Y ? 1 : 2) => D)> ? C : D;
type Z = A extends { x: infer U extends ((a: X extends Y ? 1 : 2) => D) }
  ? C
  : D;
type Z = A extends [infer U extends (new (a: X extends Y ? 1 : 2) => D)]
  ? C
  : D;
type Z = A extends [infer U extends ((a: (b: X extends Y ? 1 : 2) => D) => D)]
  ? C
  : D;
type Z = A extends infer U extends (() => infer V extends X) ? C : D;
type Z = A extends infer U extends (() => () => infer V extends X) ? C : D;
