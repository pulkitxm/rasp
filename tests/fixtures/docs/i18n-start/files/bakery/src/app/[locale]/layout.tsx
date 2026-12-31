import type { ReactNode } from "react";
import { locales } from "#i18n/routing";
import { getLocale, I18nProvider } from "#i18n/server";

export function generateStaticParams() {
  return locales.map((locale) => ({ locale }));
}

export default async function Layout({ children }: { children: ReactNode }) {
  return (
    <html lang={await getLocale()}>
      <body>
        <I18nProvider>{children}</I18nProvider>
      </body>
    </html>
  );
}
