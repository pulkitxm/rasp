type Rows = (
  // prettier-ignore
  | (Row & Cell /* one
  two */)
)[];
type Rest = (/* prettier-ignore */ | (X | Y /* one
 two */)) extends Y ? 1 : 2;
