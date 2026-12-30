import { I18nProvider } from "#i18n/server";
import { Basket } from "@/components/basket";

export default function BasketPage() {
  return (
    <main>
      <I18nProvider scope="basket">
        <Basket />
      </I18nProvider>
    </main>
  );
}
