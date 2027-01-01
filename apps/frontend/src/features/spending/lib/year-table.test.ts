import { describe, expect, it } from "vitest";

import type { TaxonomyCategory } from "@/lib/types";

import { addCells, buildYearRows, monthTotals, yearTotal } from "./year-table";

const SPENDING = "spending_categories";
const category = (id: string, sortOrder: number, parentId?: string) =>
  [id, { id, parentId, sortOrder } as TaxonomyCategory] as const;
const categories = new Map([
  category("food", 1),
  category("bills", 2),
  category("phone", 1, "bills"),
]);
const bucket = (date: string, categoryId: string, amount: number, taxonomyId = SPENDING) => ({
  date,
  categoryId,
  amount,
  taxonomyId,
  count: 1,
});

describe("buildYearRows", () => {
  const report = {
    byDayByCategory: [
      bucket("2027-02-03", "phone", 40),
      bucket("2027-01-31", "food", 10),
      bucket("2027-01-02", "food", 5),
      bucket("2027-01-02", "salary", 900, "income_sources"),
    ],
    byDay: [
      { date: "2027-01-02", income: 900, outflow: 12 },
      { date: "2027-01-31", income: 0, outflow: 10 },
      { date: "2027-02-03", income: 0, outflow: 40 },
    ],
  };
  const planned = [
    {
      paymentId: "p",
      date: "2027-03-03",
      isIncome: false,
      categoryId: "phone",
      amount: 40,
    },
    {
      paymentId: "q",
      date: "2027-03-09",
      isIncome: false,
      categoryId: "deleted",
      amount: 3,
    },
  ];
  const rows = buildYearRows(SPENDING, report, planned, categories, monthTotals(report, "outflow"));

  it("puts each amount in its month and rolls subcategories up", () => {
    const [food, bills] = rows;
    expect(food.actual.slice(0, 3)).toEqual([15, 0, 0]);
    expect(bills.actual.slice(0, 3)).toEqual([0, 40, 0]);
    expect(bills.planned.slice(0, 3)).toEqual([0, 0, 40]);
    expect(bills.children.map((row) => row.categoryId)).toEqual(["phone"]);
  });

  it("gives what has no category its own row, so the months add up", () => {
    const uncategorized = rows[2];
    expect(rows).toHaveLength(3);
    expect(uncategorized.actual[0]).toBe(7);
    expect(uncategorized.planned[2]).toBe(3);
    expect(addCells(rows).actual.slice(0, 3)).toEqual([22, 40, 0]);
    expect(yearTotal(addCells(rows))).toBe(105);
  });
});
