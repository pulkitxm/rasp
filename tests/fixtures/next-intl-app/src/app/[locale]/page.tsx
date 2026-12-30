import { useTranslations } from "next-intl";
import { Link } from "@/i18n/navigation";

export default function Home() {
  const t = useTranslations("Home");
  const points: string[] = t.raw("points");
  return (
    <main>
      <h1>{t("title", { name: "Ada" })}</h1>
      <p>
        {t.rich("intro", {
          guide: (chunks) => <Link href="/about">{chunks}</Link>,
          b: (chunks) => <b>{chunks}</b>,
          when: new Date("2026-03-01T12:00:00Z"),
        })}
      </p>
      <ul>
        {points.map((point) => (
          <li key={point}>{point}</li>
        ))}
      </ul>
      <p>{t("rank", { place: 22 })}</p>
    </main>
  );
}
