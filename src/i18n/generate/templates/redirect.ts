import { permanentRedirect as nextPermanentRedirect, redirect as nextRedirect } from "next/navigation";
import { type Href, hrefIn } from "./routing";
import type { Locale } from "./settings";

type Kind = Parameters<typeof nextRedirect>[1];
type Target = { href: Href; locale: Locale };

export function redirect({ href, locale }: Target, type?: Kind): never {
  nextRedirect(hrefIn(locale, href), type);
}

export function permanentRedirect({ href, locale }: Target, type?: Kind): never {
  nextPermanentRedirect(hrefIn(locale, href), type);
}
