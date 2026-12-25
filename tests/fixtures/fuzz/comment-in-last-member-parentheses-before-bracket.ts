type T = (X | (Y | Z // c
/* d */) /* e */)[];
type K = (
  | X
  | (
      | Y
      | Z // c
      // d
    )
  // e
)["k"];
