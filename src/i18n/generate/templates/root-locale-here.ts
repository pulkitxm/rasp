import { locale } from "next/root-params";

export async function rootLocale(): Promise<string | undefined> {
  try {
    return await segment();
  } catch {
    return undefined;
  }
}
