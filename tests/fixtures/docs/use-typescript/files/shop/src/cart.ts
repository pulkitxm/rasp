export type Item = { name: string; cents: number };

export function total(items: Item[]) {
  const currency = "EUR";
  console.log("items", items);
  return items.reduce((sum, item) => sum + item.cents, 0);
}
