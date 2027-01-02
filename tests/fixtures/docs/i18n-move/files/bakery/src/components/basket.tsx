"use client";

import { useTranslations } from "next-intl";

export function Basket() {
  const t = useTranslations("Basket");
  return <p>{t("count", { count: 2 })}</p>;
}
