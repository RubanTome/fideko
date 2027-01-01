import type { TFunction } from "i18next";

import type { RecurringPayment } from "../types/recurring";

/** Offered frequencies, in months, and the key of their text. */
const INTERVAL_KEYS: Record<number, string> = {
  0: "never",
  1: "monthly",
  2: "everyTwoMonths",
  3: "quarterly",
  6: "halfYearly",
  12: "yearly",
};
export const INTERVALS = [1, 2, 3, 6, 12];

export function intervalLabel(t: TFunction, months: number): string {
  return t(`spending:recurring.intervals.${INTERVAL_KEYS[months]}`);
}

/** A payment that waits for the user: due, and not recorded by itself. */
export function needsConfirmation(payment: RecurringPayment, todayISO: string): boolean {
  return !payment.autoRecord && !!payment.nextDueDate && payment.nextDueDate <= todayISO;
}

/** `dateISO` moved by whole months; the 31st becomes the last day of a shorter month. */
export function addMonthsISO(dateISO: string, months: number): string {
  const [year, month, day] = dateISO.split("-").map(Number);
  const monthIndex = month - 1 + months;
  const lastDay = new Date(Date.UTC(year, monthIndex + 1, 0)).getUTCDate();
  return new Date(Date.UTC(year, monthIndex, Math.min(day, lastDay))).toISOString().slice(0, 10);
}
