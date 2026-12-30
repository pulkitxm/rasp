import { permanentRedirect as nextPermanentRedirect, redirect as nextRedirect } from "next/navigation";
import type { GivenLocale } from "./keys";
import { asLocale, type Href, hrefIn } from "./routing";

type Kind = Parameters<typeof nextRedirect>[1];
type Target = { href: Href; locale: GivenLocale };

export function redirect({ href, locale }: Target, type?: Kind): never {
  nextRedirect(hrefIn(asLocale(locale), href), type);
}

export function permanentRedirect({ href, locale }: Target, type?: Kind): never {
  nextPermanentRedirect(hrefIn(asLocale(locale), href), type);
}
