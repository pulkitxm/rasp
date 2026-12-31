"use client";

import { useState } from "react";
import { useTranslations } from "#i18n";

export function Basket() {
  const t = useTranslations("Basket");
  const [count, setCount] = useState(0);
  return (
    <section>
      <p>{t("count", { count })}</p>
      <button type="button" onClick={() => setCount(count + 1)}>
        {t("add")}
      </button>
    </section>
  );
}
