import { describe, expect, it } from "vitest";

import type { PersonBreakdownRow } from "../types/report";
import { buildPersonRows } from "./people-rows";

const row = (
  personId: string | null,
  categoryId: string,
  amount: number,
  taxonomyId = "spending_categories",
): PersonBreakdownRow => ({ personId, taxonomyId, categoryId, amount });

const categories = new Map([
  ["transport", { parentId: null }],
  ["train", { parentId: "transport" }],
  ["food", { parentId: null }],
]);

describe("buildPersonRows", () => {
  it("adds up subcategories, sorts by amount and keeps the leftovers last", () => {
    const rows = buildPersonRows(
      [
        row(null, "food", 500),
        row("ana", "train", 30),
        row("ana", "transport", 10),
        row("ana", "__uncategorized__", 90),
        row("rui", "food", 200),
        row("rui", "salary", 4000, "income_sources"),
      ],
      "spending_categories",
      categories,
    );

    expect(rows).toEqual([
      { personId: "rui", amount: 200, categories: [{ id: "food", amount: 200 }] },
      {
        personId: "ana",
        amount: 130,
        categories: [
          { id: "transport", amount: 40 },
          { id: "__uncategorized__", amount: 90 },
        ],
      },
      { personId: null, amount: 500, categories: [{ id: "food", amount: 500 }] },
    ]);
  });
});
