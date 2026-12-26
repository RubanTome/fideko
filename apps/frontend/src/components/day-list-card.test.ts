import { describe, expect, it } from "vitest";
import { joinedDayCardClass } from "./day-list-card";

const header = { kind: "header" as const };
const row = { kind: "row" as const };

describe("joinedDayCardClass", () => {
  it("leaves a day's only row as a whole card", () => {
    expect(joinedDayCardClass([header, row, header, row], 1)).toBe("");
  });

  it("drops only the corners a row shares with its neighbours", () => {
    const items = [header, row, row, row, header];
    expect(joinedDayCardClass(items, 1)).toBe("rounded-b-none border-b-border shadow-none");
    expect(joinedDayCardClass(items, 2)).toBe(
      "rounded-t-none border-t-0 rounded-b-none border-b-border shadow-none",
    );
    expect(joinedDayCardClass(items, 3)).toBe("rounded-t-none border-t-0 shadow-none");
  });
});
