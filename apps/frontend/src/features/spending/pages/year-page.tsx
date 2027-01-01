import { Fragment, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { useSearchParams } from "react-router-dom";

import {
  Button,
  Card,
  Icons,
  Page,
  PageContent,
  PageHeader,
  Skeleton,
  useAmountFormatting,
  useBalancePrivacy,
  useDateFormatting,
} from "@wealthfolio/ui";

import { useTaxonomy } from "@/hooks/use-taxonomies";
import { useSettingsContext } from "@/lib/settings-provider";
import { getCategoryLabel } from "@/lib/taxonomy-labels";
import type { TaxonomyCategory } from "@/lib/types";
import { cn } from "@/lib/utils";
import { useBackNavigation } from "@/pages/layouts/mobile-stack/use-mobile-stack";

import { SpendingSetupPrompt } from "../components/spending-setup-prompt";
import { usePlannedPayments, useTodayISO } from "../hooks/use-recurring-payments";
import { useSpendingReport } from "../hooks/use-spending-report";
import { useSpendingSettings } from "../hooks/use-spending-settings";
import { INCOME_TAXONOMY, SAVINGS_TAXONOMY, SPENDING_TAXONOMY } from "../lib/spending-grid";
import { MIN_CALENDAR_YEAR, yearLabel, yearReportsRange } from "../lib/year-period";
import {
  addCells,
  buildYearRows,
  MONTHS,
  monthTotals,
  yearTotal,
  type YearCells,
  type YearRow,
} from "../lib/year-table";

const YEAR_PARAM = "year";

function useCategories(taxonomyId: string): Map<string, TaxonomyCategory> {
  const { data } = useTaxonomy(taxonomyId);
  return useMemo(
    () => new Map((data?.categories ?? []).map((category) => [category.id, category])),
    [data?.categories],
  );
}

/** A whole year at a glance: each category by month, with what is still planned. */
export default function YearPage() {
  const { t } = useTranslation();
  const goBack = useBackNavigation();
  const formatting = useDateFormatting();
  const today = useTodayISO();
  const currentYear = Number(today.slice(0, 4));
  const [params, setParams] = useSearchParams();
  const requested = Number(params.get(YEAR_PARAM));
  // Next year can be looked at too, to see what is already planned.
  const year =
    Number.isInteger(requested) && requested >= MIN_CALENDAR_YEAR && requested <= currentYear + 1
      ? requested
      : currentYear;
  const setYear = (next: number) => setParams({ [YEAR_PARAM]: String(next) }, { replace: true });

  const { settings } = useSettingsContext();
  const timezone = settings?.timezone;
  const { isEnabled, isLoading: settingsLoading } = useSpendingSettings();
  const request = useMemo(() => {
    const range = yearReportsRange(year, timezone);
    return {
      startDate: range.start.toISOString(),
      endDate: range.end.toISOString(),
    };
  }, [year, timezone]);
  const { data: report, isError } = useSpendingReport(request, isEnabled);
  const planned = usePlannedPayments(`${year}-01-01`, `${year}-12-31`);

  const spendingCategories = useCategories(SPENDING_TAXONOMY);
  const incomeCategories = useCategories(INCOME_TAXONOMY);
  const savingsCategories = useCategories(SAVINGS_TAXONOMY);

  const table = useMemo(() => {
    if (!report) return null;
    const income = buildYearRows(
      INCOME_TAXONOMY,
      report,
      planned.filter((payment) => payment.isIncome),
      incomeCategories,
      monthTotals(report, "income"),
    );
    const spending = buildYearRows(
      SPENDING_TAXONOMY,
      report,
      planned.filter((payment) => !payment.isIncome),
      spendingCategories,
      monthTotals(report, "outflow"),
    );
    const savings = buildYearRows(SAVINGS_TAXONOMY, report, [], savingsCategories);
    const incomeTotal = addCells(income);
    const spendingTotal = addCells(spending);
    const left = (kind: keyof YearCells) =>
      MONTHS.map((month) => incomeTotal[kind][month] - spendingTotal[kind][month]);
    return {
      sections: [
        {
          id: "income",
          title: t("common:income"),
          rows: income,
          total: incomeTotal,
          categories: incomeCategories,
        },
        {
          id: "spending",
          title: t("spending:cashFlow.spending"),
          rows: spending,
          total: spendingTotal,
          categories: spendingCategories,
        },
        {
          id: "savings",
          title: t("spending:cashFlow.saving"),
          rows: savings,
          total: addCells(savings),
          categories: savingsCategories,
        },
      ].filter((section) => section.rows.length > 0),
      left: {
        actual: left("actual"),
        planned: left("planned"),
      } satisfies YearCells,
    };
  }, [report, planned, incomeCategories, spendingCategories, savingsCategories, t]);

  const currency = report?.baseCurrency || settings?.baseCurrency || "USD";
  const currentMonth = year === currentYear ? Number(today.slice(5, 7)) - 1 : -1;

  const yearSwitcher = (
    <div className="flex items-center gap-1">
      <Button
        variant="ghost"
        size="icon"
        aria-label={t("spending:year.previous")}
        disabled={year <= MIN_CALENDAR_YEAR}
        onClick={() => setYear(year - 1)}
      >
        <Icons.ChevronLeft className="size-4 rtl:rotate-180" />
      </Button>
      <span className="min-w-12 text-center text-lg font-semibold tabular-nums" aria-live="polite">
        {yearLabel(year, formatting)}
      </span>
      <Button
        variant="ghost"
        size="icon"
        aria-label={t("spending:year.next")}
        disabled={year > currentYear}
        onClick={() => setYear(year + 1)}
      >
        <Icons.ChevronRight className="size-4 rtl:rotate-180" />
      </Button>
    </div>
  );

  return (
    <Page>
      <PageHeader
        heading={t("spending:year.title")}
        text={t("spending:year.subtitle")}
        onBack={goBack}
        actions={isEnabled && yearSwitcher}
      />
      <PageContent className="space-y-3">
        {!settingsLoading && !isEnabled ? (
          <SpendingSetupPrompt />
        ) : isError ? (
          <p className="text-muted-foreground py-8 text-center text-sm">
            {t("spending:year.loadFailed")}
          </p>
        ) : !table ? (
          <Skeleton className="h-96" />
        ) : table.sections.length === 0 ? (
          <p className="text-muted-foreground py-8 text-center text-sm">
            {t("spending:year.empty", { year: yearLabel(year, formatting) })}
          </p>
        ) : (
          <>
            <Card className="overflow-x-auto p-0">
              <table className="w-full text-sm tabular-nums">
                <thead>
                  <tr className="text-muted-foreground border-border border-b text-xs">
                    <th scope="col" className={cn(nameCell, "text-start font-medium")}>
                      {t("spending:filters.category")}
                    </th>
                    <th scope="col" className={cn(amountCell, "font-medium")}>
                      {t("common:total")} ({currency})
                    </th>
                    {MONTHS.map((month) => (
                      <th
                        key={month}
                        scope="col"
                        aria-current={month === currentMonth ? "date" : undefined}
                        className={cn(
                          amountCell,
                          "font-medium",
                          month === currentMonth && "text-foreground",
                        )}
                      >
                        {formatting.formatCalendarDate(
                          { year, month: month + 1, day: 1 },
                          { calendar: "gregory", month: "short" },
                        )}
                      </th>
                    ))}
                  </tr>
                </thead>
                <tbody>
                  {table.sections.map((section) => (
                    <Fragment key={section.id}>
                      <AmountRow
                        name={section.title}
                        cells={section.total}
                        currency={currency}
                        isTotal
                      />
                      {section.rows.map((row) => (
                        <CategoryRows
                          key={row.categoryId}
                          row={row}
                          categories={section.categories}
                          currency={currency}
                        />
                      ))}
                    </Fragment>
                  ))}
                  <AmountRow
                    name={t("spending:year.left")}
                    cells={table.left}
                    currency={currency}
                    isTotal
                  />
                </tbody>
              </table>
            </Card>
            {planned.length > 0 && (
              <p className="text-muted-foreground text-xs">{t("spending:year.plannedHint")}</p>
            )}
          </>
        )}
      </PageContent>
    </Page>
  );
}

const nameCell = "bg-card sticky start-0 z-10 max-w-36 px-3 py-2 sm:max-w-52";
const amountCell = "px-2 py-2 text-end whitespace-nowrap";

function CategoryRows({
  row,
  categories,
  currency,
}: {
  row: YearRow;
  categories: ReadonlyMap<string, TaxonomyCategory>;
  currency: string;
}) {
  const { t } = useTranslation();
  const [open, setOpen] = useState(false);
  const nameOf = (categoryId: string) => {
    const category = categories.get(categoryId);
    return category
      ? getCategoryLabel(t, category.taxonomyId, category.id, category.name)
      : t("spending:dashboard.uncategorized");
  };
  const name = nameOf(row.categoryId);

  return (
    <>
      <AmountRow
        cells={row}
        currency={currency}
        name={
          row.children.length === 0 ? (
            <span className="block ps-5">{name}</span>
          ) : (
            <button
              type="button"
              aria-expanded={open}
              onClick={() => setOpen((value) => !value)}
              className="flex items-center gap-1 text-start"
            >
              <Icons.ChevronRight
                aria-hidden="true"
                className={cn(
                  "size-4 shrink-0 transition-transform rtl:rotate-180",
                  open && "rotate-90 rtl:rotate-90",
                )}
              />
              {name}
            </button>
          )
        }
      />
      {open &&
        row.children.map((child) => (
          <AmountRow
            key={child.categoryId}
            cells={child}
            currency={currency}
            name={<span className="block ps-9">{nameOf(child.categoryId)}</span>}
            className="text-muted-foreground"
          />
        ))}
    </>
  );
}

/** Whole units, without the currency of the header, so that twelve months fit on a screen. */
function Amount({ value, currency }: { value: number; currency: string }) {
  const { isBalanceHidden } = useBalancePrivacy();
  const { formatDecimalAmount } = useAmountFormatting();
  if (isBalanceHidden) return "••••";
  return formatDecimalAmount(value, currency, { maximumFractionDigits: 0 });
}

function AmountRow({
  name,
  cells,
  currency,
  isTotal = false,
  className,
}: {
  name: React.ReactNode;
  cells: YearCells;
  currency: string;
  isTotal?: boolean;
  className?: string;
}) {
  return (
    <tr
      className={cn(
        "border-border border-b last:border-b-0",
        isTotal && "bg-muted font-semibold",
        className,
      )}
    >
      <th
        scope="row"
        className={cn(nameCell, "text-start", isTotal ? "bg-muted font-semibold" : "font-normal")}
      >
        {name}
      </th>
      <td className={cn(amountCell, !isTotal && "font-medium")}>
        <Amount value={yearTotal(cells)} currency={currency} />
      </td>
      {MONTHS.map((month) => {
        const planned = cells.planned[month];
        const amount = cells.actual[month] + planned;
        return (
          <td key={month} className={cn(amountCell, planned !== 0 && "italic opacity-60")}>
            {amount === 0 ? (
              <span className="text-muted-foreground">–</span>
            ) : (
              <Amount value={amount} currency={currency} />
            )}
          </td>
        );
      })}
    </tr>
  );
}
