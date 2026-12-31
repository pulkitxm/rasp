import { useTranslations } from "next-intl";
import { Basket } from "@/components/basket";
import { Link } from "@/i18n/navigation";

export default function Home() {
  const t = useTranslations("Home");
  return (
    <main>
      <h1>{t("title")}</h1>
      <p>{t("price", { price: 4.5 })}</p>
      <Basket />
      <Link href="/story">{t("story")}</Link>
    </main>
  );
}
