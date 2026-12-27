import { DashboardCard } from "@/components/dashboard-card";
import { getNetWorthCategoryLabel } from "@/lib/net-worth-category-label";
import type { NetWorthResponse } from "@/lib/types";
import { PrivacyAmount, Skeleton } from "@wealthfolio/ui";
import { useTranslation } from "react-i18next";
import { ViewAllLink } from "./view-all-link";

/** What is owned, by kind, and what is owed. */
export function WealthCard({
  netWorth,
  isLoading,
}: {
  netWorth?: NetWorthResponse;
  isLoading: boolean;
}) {
  const { t } = useTranslation();
  const rows = [
    ...(netWorth?.assets.breakdown ?? []).map((item) => ({
      key: item.category,
      label: getNetWorthCategoryLabel(t, item.category, item.name),
      value: Number(item.value),
    })),
    {
      key: "liabilities",
      label: t("insights:networth.breakdown_table.liabilities"),
      value: -Number(netWorth?.liabilities.total ?? 0),
    },
  ].filter((row) => row.value !== 0);

  return (
    <DashboardCard title={t("common:nav.section_wealth")} action={<ViewAllLink to="/net-worth" />}>
      {isLoading ? (
        <Skeleton className="h-36 w-full" />
      ) : rows.length === 0 ? (
        <p className="text-muted-foreground py-6 text-center text-sm">
          {t("insights:networth.no_assets_found")}
        </p>
      ) : (
        <dl className="divide-border/50 divide-y text-sm">
          {rows.map((row) => (
            <div key={row.key} className="flex items-baseline justify-between gap-3 py-2.5">
              <dt className="truncate font-medium">{row.label}</dt>
              <dd className="shrink-0 tabular-nums">
                <PrivacyAmount value={row.value} currency={netWorth?.currency ?? "USD"} />
              </dd>
            </div>
          ))}
        </dl>
      )}
    </DashboardCard>
  );
}
