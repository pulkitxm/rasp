"use client";

import { type Locale, useLocale, useTranslations } from "next-intl";
import { Link, usePathname, useRouter } from "@/i18n/navigation";
import { routing } from "@/i18n/routing";

export function Menu() {
  const t = useTranslations("Nav");
  const locale = useLocale();
  const router = useRouter();
  const pathname = usePathname();
  return (
    <nav>
      <Link href="/">{t("home")}</Link>
      <Link href={{ pathname: "/cart", query: { from: "menu" } }}>{t("cart")}</Link>
      <Link href="/about">{t("about")}</Link>
      <select
        aria-label={t("language")}
        value={locale}
        onChange={(event) =>
          router.replace(pathname, { locale: event.target.value as Locale })
        }
      >
        {routing.locales.map((each) => (
          <option key={each} value={each}>
            {each}
          </option>
        ))}
      </select>
      {routing.locales.map((each) => (
        <Link key={each} href={pathname} locale={each}>
          {each}
        </Link>
      ))}
    </nav>
  );
}
