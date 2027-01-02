import { getFormatter, getLocale, getTranslations } from "next-intl/server";

const opened = new Date("2025-06-01T09:30:00Z");
const today = new Date("2026-06-01T09:30:00Z");

export default async function About() {
  const [t, format, locale] = await Promise.all([
    getTranslations("About"),
    getFormatter(),
    getLocale(),
  ]);
  return (
    <main data-locale={locale}>
      <h1>{t("title")}</h1>
      <p>{t("body")}</p>
      <p>{t("opened", { ago: format.relativeTime(opened, today) })}</p>
      <p>{format.dateTime(opened, "short")}</p>
      <p>{format.dateTime(opened, { dateStyle: "full", timeStyle: "short" })}</p>
      <p>{format.number(1234.5, "price")}</p>
      <p>{format.list(["a", "b", "c"], { type: "conjunction" })}</p>
      <div dangerouslySetInnerHTML={{ __html: t.raw("legal") }} />
    </main>
  );
}
