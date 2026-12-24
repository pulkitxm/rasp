type A = /* k */ (| B) | C;
type D = // c
  /* k */ (| B) | C;
type E = Q & (
  /* k */ (| B) | C);
type F = Q & /* k */ ((| B) | C);
type G = keyof /* k */ ((| B) | (C | D));
type H = (
  /* k */ (| B) | C)[];
type I = Q | (/* k */ (| B) | C);
type J = X extends //
  /* k */ (| B) | C ? // c
  /* k */ (| D) | E : F;
let x: // c
  /* k */ (| B) | C;
type K = Q |
  /** @type {X} */ (B | C);
