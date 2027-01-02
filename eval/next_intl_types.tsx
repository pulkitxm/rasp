import { type Key, useFormatter, useTranslations } from "#i18n";

export function Typed({ some, any }: { some: Key<"Nav">; any: string }) {
  const all = useTranslations();
  const cart = useTranslations("Cart");
  const home = useTranslations("Home");
  const nav = useTranslations("Nav");
  const format = useFormatter();
  // @ts-expect-error
  useTranslations("Nope");
  // @ts-expect-error
  cart("nothing");
  // @ts-expect-error
  cart("items");
  // @ts-expect-error
  cart("items", { count: "1", price: 2 });
  // @ts-expect-error
  cart("items", { count: 1 });
  // @ts-expect-error
  home.rich("intro", { when: new Date() });
  // @ts-expect-error
  home.raw("nope");
  // @ts-expect-error
  home.has("nope");
  // @ts-expect-error
  nav(any);
  // @ts-expect-error
  format.number(1, "nostyle");
  return [
    nav(some),
    all("Nav.home"),
    all("Home.title", { name: "x" }),
    cart("items", { count: 1, price: 2 }),
    cart("owner", { role: "admin" }),
    home("rank", { place: 1 }),
    home.raw("points")[0],
    home.has("points"),
    format.number(1, "price"),
  ];
}
