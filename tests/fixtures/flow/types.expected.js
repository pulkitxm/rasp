/* @flow */
import type { A } from "./a";
import { type B, c } from "./b";
type Obj = {
  a: string,
  b: ?number,
  c?: Array<?string>,
  m(x: string): void,
  [key: string]: any,
};
type Small = { a: string, b: number };
interface I {
  a: string;
  b(x: number): void;
}
declare class D {
  a: string;
  m(): void;
}
declare function foo(x: string): void;
export type U = "a" | "b" | { a: string };
export type F = (string, number) => Promise<void>;
type G<T> = { value: T };
class X extends Y<Z> {
  prop: ?string;
  static s: number = 1;
  m(x: ?(string[]), y?: { a: string, b: number }): Promise<Array<string>> {
    return new Map<string, number>();
  }
}
function f<T>(x: T, ...rest: Array<string>): ?T {
  return foo<T>(x);
}
const o = { a: 1, 1: 2 };
const p = { a: 1, b: 2, "3": 1 };
let v: {
  [k: string]: {
    aaaaaaaaaaaaaaaaaaaaaaaaa: string,
    bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb: number,
  },
} = {};
(a?.b).c;
type Long = {
  aaaaaaaaaaaaaaaaaaaaaaaaaaaaaa: string,
  bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb: string,
  ccccccccc: string,
};
type N = {
  m: ?string,
  n: ?(A | B),
  p: ?() => void,
  q: Array<?(string[])>,
  r: ?(A & B),
  s: { t: 1, "2": 3 },
};
const { a, b }: { a: string, b: { c: number, d: string } } = props;
export default function Component({
  title,
  onPress,
}: {
  title: string,
  onPress: () => void,
}) {
  return <View<T> title={title} />;
}
const reducer = (state: State = initial, action: Action): State => {
  switch (action.type) {
    default:
      return state;
  }
};
type Calls = {
  run: ?(a: string) => void,
  stop?: ?() => void,
  both: A | ?(() => void),
  list: (?(() => void))[],
};
async function load(
  aaaaaaaaaaaaaaaaaaaaaa: string,
  bbbbbbbbbbbbbbbbbb: string,
): Promise<?{ name: string, size: number }> {
  return null;
}
const make = (): ?(() => void) => null;
