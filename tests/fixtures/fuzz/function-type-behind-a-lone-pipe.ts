type Handler =
  /** called for each event */
  | ((firstArgumentName: FirstVeryLongTypeName, secondArgument: SecondVeryLongTypeName) => void);
type T = | // b
((// c
) => A);
