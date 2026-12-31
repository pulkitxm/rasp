import { useTranslations } from "#i18n";

export default function Home() {
  const t = useTranslations("Home");
  return (
    <main>
      <h1>{t("title")}</h1>
      <p>{t("greeting", { name: "Ada" })}</p>
    </main>
  );
}
