"use client";

import { useFormatter, useTranslations } from "next-intl";
import { useState } from "react";

export function Counter() {
  const t = useTranslations("Cart");
  const format = useFormatter();
  const [count, setCount] = useState(2);
  return (
    <section>
      <p>{t("items", { count, price: count * 9.5 })}</p>
      <p>{t("owner", { role: "admin" })}</p>
      <p>{format.number(0.256, { style: "percent" })}</p>
      <button type="button" onClick={() => setCount(count + 1)}>
        {t("add")}
      </button>
    </section>
  );
}
