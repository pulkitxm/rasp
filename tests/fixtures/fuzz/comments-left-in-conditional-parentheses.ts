type A = (B extends A ? B : (C
/* a */ )
/* b */ ) | X;
type H = (B extends A ? B : (C
/* a */) /* b */) | X;
type I = keyof (Y | (B extends A ? B : (C
/* a */) /* b */));
type J = (Y | (B extends A ? B : (C
/* a */) // b
))[];
type K = X | (B extends A ? B : (C
/* a */) /* b */) & (D);
type F = D & (
  /** Has a @type field. */
  // @ts-ignore
  Bad<1> | null);
let a: (
/** @type {Y} */
// c
B | null) | C;
