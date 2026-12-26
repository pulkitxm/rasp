type A = { [K in // c
  | keyof B
  | keyof C]: 1 };
type A = { [K in // c
  B | C]: 1 };
type A = { [K in // c
  // d
  | B | C]: 1 };
type A = { [K in /* c */
  | B | C]: 1 };
type A = { [K // c
  in B | C]: 1 };
type A = { [K in // c
  | B | C as D]: 1 };
type A = { [K in // c
  keyof B]: 1 };
