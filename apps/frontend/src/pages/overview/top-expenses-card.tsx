import { DashboardCard } from "@/components/dashboard-card";
import { buildWhereItWentRows } from "@/features/spending/lib/category-rollup";
import { spendingActivityHref } from "@/features/spending/lib/navigation";
import type { MonthlyReport } from "@/features/spending/types/report";
import { useTaxonomy } from "@/hooks/use-taxonomies";
import { getCategoryLabel } from "@/lib/taxonomy-labels";
import { PrivacyAmount, Skeleton } from "@wealthfolio/ui";
import { useMemo } from "react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router-dom";
import { ViewAllLink } from "./view-all-link";

const MAX_CATEGORIES = 6;

/** The year's largest expense categories. */
export function TopExpensesCard({
  report,
  isLoading,
}: {
  report?: MonthlyReport;
  isLoading: boolean;
}) {
  const { t } = useTranslation();
  const { data: taxonomy } = useTaxonomy("spending_categories");
  const rows = useMemo(() => {
    const categoriesMeta = new Map(
      (taxonomy?.categories ?? []).map((category) => [
        category.id,
        {
          name: getCategoryLabel(t, category.taxonomyId, category.id, category.name),
          color: category.color ?? null,
          icon: category.icon ?? null,
          parentId: category.parentId ?? null,
        },
      ]),
    );
    return buildWhereItWentRows({
      spendingBreakdown: report?.spendingBreakdown ?? [],
      priorSpendingBreakdown: [],
      categoriesMeta,
      totalSaved: 0,
      priorSaved: 0,
      uncategorizedLabel: t("spending:insightsPage.uncategorized"),
      savingsLabel: t("spending:cashFlow.saving"),
    }).slice(0, MAX_CATEGORIES);
  }, [report, taxonomy, t]);
  const largest = rows[0]?.amount ?? 0;

  return (
    <DashboardCard
      title={t("dashboard:overview.top_expenses")}
      subtitle={t("dashboard:overview.this_year")}
      action={<ViewAllLink to="/insights?tab=spending" />}
    >
      {isLoading ? (
        <Skeleton className="h-48 w-full" />
      ) : rows.length === 0 ? (
        <p className="text-muted-foreground py-6 text-center text-sm">
          {t("dashboard:overview.no_expenses")}
        </p>
      ) : (
        <ul className="space-y-1">
          {rows.map((row) => (
            <li key={row.id}>
              <Link
                to={spendingActivityHref(row.id)}
                className="hover:bg-muted/50 -mx-2 block rounded-md px-2 py-2 transition-colors"
              >
                <div className="flex items-baseline justify-between gap-3 text-sm">
                  <span className="truncate font-medium">{row.name}</span>
                  <PrivacyAmount
                    value={row.amount}
                    currency={report?.baseCurrency ?? "USD"}
                    className="shrink-0 tabular-nums"
                  />
                </div>
                <div className="bg-muted/60 mt-1.5 h-1.5 overflow-hidden rounded-full">
                  <div
                    className="bg-primary h-full rounded-full"
                    style={{
                      width: `${(row.amount / largest) * 100}%`,
                      ...(row.color && { backgroundColor: row.color }),
                    }}
                  />
                </div>
              </Link>
            </li>
          ))}
        </ul>
      )}
    </DashboardCard>
  );
}
