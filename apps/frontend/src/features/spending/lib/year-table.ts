import type { TaxonomyCategory } from "@/lib/types";

import type { PlannedPayment } from "../types/recurring";
import type { MonthlyReport } from "../types/report";
import { topCategoryId } from "./category-rollup";
import { UNCATEGORIZED_ID } from "./people-rows";

export const MONTHS = Array.from({ length: 12 }, (_, month) => month);

/** One amount per month: what was recorded and what is still planned. */
export interface YearCells {
  actual: number[];
  planned: number[];
}

export interface YearRow extends YearCells {
  categoryId: string;
  /** Subcategories; amounts put on the category itself are in the row only. */
  children: YearRow[];
}

const emptyCells = (): YearCells => ({
  actual: MONTHS.map(() => 0),
  planned: MONTHS.map(() => 0),
});
const sum = (values: readonly number[]) => values.reduce((total, value) => total + value, 0);
const monthOf = (isoDate: string) => Number(isoDate.slice(5, 7)) - 1;

/** Recorded and planned amounts of the whole year. */
export function yearTotal(cells: YearCells): number {
  return sum(cells.actual) + sum(cells.planned);
}

export function addCells(rows: readonly YearCells[]): YearCells {
  const total = emptyCells();
  for (const row of rows) {
    for (const month of MONTHS) {
      total.actual[month] += row.actual[month];
      total.planned[month] += row.planned[month];
    }
  }
  return total;
}

/**
 * The categories of one taxonomy over a year, month by month. `monthTotals` are the
 * recorded totals, so what has no category gets its own row and the table adds up.
 */
export function buildYearRows(
  taxonomyId: string,
  report: Pick<MonthlyReport, "byDayByCategory">,
  planned: readonly PlannedPayment[],
  categories: ReadonlyMap<string, TaxonomyCategory>,
  monthTotals?: readonly number[],
): YearRow[] {
  const meta = categories as Map<string, TaxonomyCategory>;
  const rows = new Map<string, YearRow>();
  const rowFor = (into: Map<string, YearRow>, categoryId: string) => {
    let row = into.get(categoryId);
    if (!row) {
      row = { categoryId, children: [], ...emptyCells() };
      into.set(categoryId, row);
    }
    return row;
  };
  const children = new Map<string, Map<string, YearRow>>();
  const add = (kind: keyof YearCells, categoryId: string, month: number, amount: number) => {
    const known = categories.has(categoryId) ? categoryId : UNCATEGORIZED_ID;
    const top = topCategoryId(known, meta);
    rowFor(rows, top)[kind][month] += amount;
    if (top === known) return;
    const siblings = children.get(top) ?? new Map<string, YearRow>();
    children.set(top, siblings);
    rowFor(siblings, known)[kind][month] += amount;
  };

  for (const bucket of report.byDayByCategory) {
    if (bucket.taxonomyId === taxonomyId) {
      add("actual", bucket.categoryId, monthOf(bucket.date), bucket.amount);
    }
  }
  if (monthTotals) {
    const listed = addCells([...rows.values()]).actual;
    for (const month of MONTHS) {
      const missing = monthTotals[month] - listed[month];
      if (Math.abs(missing) >= 0.005) add("actual", UNCATEGORIZED_ID, month, missing);
    }
  }
  for (const payment of planned) {
    add("planned", payment.categoryId ?? UNCATEGORIZED_ID, monthOf(payment.date), payment.amount);
  }

  const order = (row: YearRow) =>
    categories.get(row.categoryId)?.sortOrder ?? Number.MAX_SAFE_INTEGER;
  const sorted = (list: Iterable<YearRow>) => [...list].sort((a, b) => order(a) - order(b));
  return sorted(rows.values()).map((row) => ({
    ...row,
    children: sorted(children.get(row.categoryId)?.values() ?? []),
  }));
}

/** Recorded income or spending of each month. */
export function monthTotals(
  report: Pick<MonthlyReport, "byDay">,
  side: "income" | "outflow",
): number[] {
  const totals = emptyCells().actual;
  for (const day of report.byDay) totals[monthOf(day.date)] += day[side];
  return totals;
}
