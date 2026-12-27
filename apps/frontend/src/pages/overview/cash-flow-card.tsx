import { DashboardCard } from "@/components/dashboard-card";
import type { PeriodSummary } from "@/features/spending/types/report";
import { cn } from "@/lib/utils";
import { PrivacyAmount, Skeleton } from "@wealthfolio/ui";
import { useTranslation } from "react-i18next";
import { ViewAllLink } from "./view-all-link";

interface CashFlowCardProps {
  month?: PeriodSummary;
  year?: PeriodSummary;
  elapsedMonths: number;
  currency: string;
  isLoading: boolean;
  isError: boolean;
}

/** Income, expenses and what is left of them: this month, this year and on average. */
export function CashFlowCard({
  month,
  year,
  elapsedMonths,
  currency,
  isLoading,
  isError,
}: CashFlowCardProps) {
  const { t } = useTranslation();
  const rows = [
    { key: "income", label: t("spending:cashFlow.income"), of: (s: PeriodSummary) => s.income },
    {
      key: "expenses",
      label: t("dashboard:overview.expenses"),
      of: (s: PeriodSummary) => s.outflow,
    },
    {
      key: "savings",
      label: t("dashboard:overview.savings"),
      of: (s: PeriodSummary) => s.income - s.outflow,
    },
  ];

  return (
    <DashboardCard title={t("common:nav.cash_flow")} action={<ViewAllLink to="/cashflow" />}>
      {isLoading ? (
        <Skeleton className="h-36 w-full" />
      ) : isError || !month || !year ? (
        <p className="text-muted-foreground py-6 text-center text-sm">
          {t("dashboard:overview.load_error")}
        </p>
      ) : (
        <table className="w-full text-sm">
          <thead className="text-muted-foreground text-xs">
            <tr>
              <td />
              <th scope="col" className="pb-2 text-end font-medium">
                {t("spending:period.thisMonth")}
              </th>
              <th scope="col" className="pb-2 text-end font-medium">
                {t("dashboard:overview.this_year")}
              </th>
              <th scope="col" className="hidden pb-2 text-end font-medium sm:table-cell">
                {t("dashboard:overview.monthly_average")}
              </th>
            </tr>
          </thead>
          <tbody className="divide-border/50 divide-y tabular-nums">
            {rows.map(({ key, label, of }) => {
              const emphasis = key === "savings" && "font-semibold";
              return (
                <tr key={key}>
                  <th scope="row" className={cn("py-3 text-start font-medium", emphasis)}>
                    {label}
                  </th>
                  <td className={cn("py-3 text-end", emphasis)}>
                    <PrivacyAmount value={of(month)} currency={currency} />
                  </td>
                  <td className={cn("py-3 text-end", emphasis)}>
                    <PrivacyAmount value={of(year)} currency={currency} />
                  </td>
                  <td className={cn("hidden py-3 text-end sm:table-cell", emphasis)}>
                    <PrivacyAmount value={of(year) / elapsedMonths} currency={currency} />
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
      )}
    </DashboardCard>
  );
}
