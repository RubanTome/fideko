import { describe, expect, it } from "vitest";

import type { RecurringPayment } from "../types/recurring";
import { addMonthsISO, needsConfirmation } from "./recurring";

describe("addMonthsISO", () => {
  it("keeps the day, or takes the last one of a shorter month", () => {
    expect(addMonthsISO("2027-01-15", 1)).toBe("2027-02-15");
    expect(addMonthsISO("2027-01-31", 1)).toBe("2027-02-28");
    expect(addMonthsISO("2027-12-31", 2)).toBe("2028-02-29");
  });
});

describe("needsConfirmation", () => {
  const payment = {
    autoRecord: false,
    nextDueDate: "2027-01-10",
  } as RecurringPayment;
  it("is for payments due today or before that do not record themselves", () => {
    expect(needsConfirmation(payment, "2027-01-10")).toBe(true);
    expect(needsConfirmation(payment, "2027-01-09")).toBe(false);
    expect(needsConfirmation({ ...payment, autoRecord: true }, "2027-01-10")).toBe(false);
    expect(needsConfirmation({ ...payment, nextDueDate: null }, "2027-01-10")).toBe(false);
  });
});
