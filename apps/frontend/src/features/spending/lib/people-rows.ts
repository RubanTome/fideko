import type { PersonBreakdownRow } from "../types/report";
import { topCategoryId, type RollupMeta } from "./category-rollup";

export const UNCATEGORIZED_ID = "__uncategorized__";

export interface PersonRow {
  /** `null` groups what is for no one in particular. */
  personId: string | null;
  amount: number;
  categories: { id: string; amount: number }[];
}

/** One row per person, each with their top-level categories, largest first. */
export function buildPersonRows(
  breakdown: readonly PersonBreakdownRow[],
  taxonomyId: string,
  categories: Map<string, RollupMeta>,
): PersonRow[] {
  const byPerson = new Map<string | null, Map<string, number>>();
  for (const row of breakdown) {
    if (row.taxonomyId !== taxonomyId) continue;
    const amounts = byPerson.get(row.personId) ?? new Map<string, number>();
    const categoryId = topCategoryId(row.categoryId, categories);
    amounts.set(categoryId, (amounts.get(categoryId) ?? 0) + row.amount);
    byPerson.set(row.personId, amounts);
  }

  return Array.from(byPerson, ([personId, amounts]) => ({
    personId,
    amount: Array.from(amounts.values()).reduce((sum, amount) => sum + amount, 0),
    categories: Array.from(amounts, ([id, amount]) => ({ id, amount }))
      .filter((category) => Math.abs(category.amount) >= 0.005)
      .sort((a, b) => last(a.id === UNCATEGORIZED_ID, b.id === UNCATEGORIZED_ID, a, b)),
  }))
    .filter((row) => row.categories.length > 0)
    .sort((a, b) => last(a.personId === null, b.personId === null, a, b));
}

/** Largest first, with the "no one" and "uncategorized" leftovers at the end. */
function last(aLast: boolean, bLast: boolean, a: { amount: number }, b: { amount: number }) {
  return Number(aLast) - Number(bLast) || b.amount - a.amount;
}
