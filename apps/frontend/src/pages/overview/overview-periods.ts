import {
  daysInCalendarMonth,
  getZonedDateParts,
  zonedCalendarDateBoundaryToDate,
} from "@/features/spending/lib/timezone";
import type { ReportRequest } from "@/features/spending/types/report";

/**
 * The current month and the year up to that month's end. Both run to the end of
 * the month, so an entry dated later this month counts in each of them.
 */
export function overviewPeriods(now: Date, timezone?: string | null) {
  const { year, month } = getZonedDateParts(now, timezone);
  const start = (startMonth: number) =>
    zonedCalendarDateBoundaryToDate(
      { year, month: startMonth, day: 1 },
      "start",
      timezone,
    ).toISOString();
  const endDate = zonedCalendarDateBoundaryToDate(
    { year, month, day: daysInCalendarMonth(year, month) },
    "end",
    timezone,
  ).toISOString();

  return {
    month: { startDate: start(month), endDate } satisfies ReportRequest,
    year: { startDate: start(1), endDate } satisfies ReportRequest,
    /** Months of the year so far, the current one included: the divisor of the averages. */
    elapsedMonths: month,
  };
}
