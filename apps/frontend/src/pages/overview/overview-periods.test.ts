import { describe, expect, it } from "vitest";
import { overviewPeriods } from "./overview-periods";

describe("overviewPeriods", () => {
  it("covers the whole current month and the year up to its end", () => {
    const periods = overviewPeriods(new Date("2027-02-10T12:00:00Z"), "UTC");
    expect(periods.month.startDate).toBe("2027-02-01T00:00:00.000Z");
    expect(periods.year.startDate).toBe("2027-01-01T00:00:00.000Z");
    expect(periods.month.endDate.slice(0, 10)).toBe("2027-02-28");
    expect(periods.year.endDate).toBe(periods.month.endDate);
    expect(periods.elapsedMonths).toBe(2);
  });

  it("uses the calendar day of the configured timezone", () => {
    // Already 1 January in Zurich.
    const periods = overviewPeriods(new Date("2026-12-31T23:30:00Z"), "Europe/Zurich");
    expect(periods.year.startDate).toBe("2026-12-31T23:00:00.000Z");
    expect(periods.elapsedMonths).toBe(1);
  });
});
