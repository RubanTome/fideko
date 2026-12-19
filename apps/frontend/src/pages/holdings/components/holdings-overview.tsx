import { useBalancePrivacy } from "@/hooks/use-balance-privacy";
import type { Holding } from "@/lib/types";
import { AmountDisplay, chartSliceColor, GainPercent, useNumberFormatting } from "@wealthfolio/ui";
import { Card } from "@wealthfolio/ui/components/ui/card";
import { Skeleton } from "@wealthfolio/ui/components/ui/skeleton";
import { useMemo, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { getHoldingsOverview } from "./holdings-overview-data";
import { getHoldingTypeTranslationKey } from "./holdings-type-filter";

interface HoldingsOverviewProps {
  /** The open holdings of the account scope, whatever the table's own filters. */
  holdings: Holding[];
  baseCurrency: string;
  isLoading: boolean;
}

/** Key figures of the current scope and its split by type, above the holdings list. */
export function HoldingsOverview({ holdings, baseCurrency, isLoading }: HoldingsOverviewProps) {
  const { t } = useTranslation();
  const { isBalanceHidden } = useBalancePrivacy();
  const formatting = useNumberFormatting();
  const overview = useMemo(() => getHoldingsOverview(holdings), [holdings]);

  const amount = (value: number | null, colorFormat = false) =>
    value === null ? (
      <span className="text-muted-foreground">—</span>
    ) : (
      <AmountDisplay
        value={value}
        currency={baseCurrency}
        isHidden={isBalanceHidden}
        colorFormat={colorFormat}
      />
    );
  const gainPercent = (value: number | null) =>
    value === null ? null : <GainPercent value={value} className="text-xs" />;

  return (
    <section className="@container mb-6 space-y-4" data-testid="holdings-overview">
      <div className="grid grid-cols-2 gap-3 @min-[44rem]:grid-cols-4">
        <Stat label={t("holdings:total_value")} isLoading={isLoading}>
          {amount(overview.value)}
        </Stat>
        <Stat
          label={t("holdings:unrealized_pnl")}
          isLoading={isLoading}
          detail={gainPercent(overview.unrealizedGainPct)}
        >
          {amount(overview.unrealizedGain, true)}
        </Stat>
        <Stat
          label={t("holdings:day_pnl")}
          isLoading={isLoading}
          detail={gainPercent(overview.dayChangePct)}
        >
          {amount(overview.dayChange, true)}
        </Stat>
        <Stat
          label={t("holdings:cash")}
          isLoading={isLoading}
          detail={
            overview.cashShare === null ? null : (
              <span className="text-muted-foreground text-xs tabular-nums">
                {formatting.formatPercent(overview.cashShare)}
              </span>
            )
          }
        >
          {amount(overview.cash)}
        </Stat>
      </div>

      {!isLoading && overview.types.length > 0 && (
        <div className="space-y-2.5 px-1">
          <div aria-hidden className="flex h-2.5 gap-0.5 overflow-hidden rounded-full">
            {overview.types.map((type, index) => (
              <span
                key={type.key ?? "other"}
                className="h-full"
                style={{ width: `${type.share * 100}%`, backgroundColor: typeColor(type, index) }}
              />
            ))}
          </div>
          <ul className="text-muted-foreground flex flex-wrap gap-x-5 gap-y-1.5 text-xs">
            {overview.types.map((type, index) => (
              <li key={type.key ?? "other"} className="flex items-center gap-1.5">
                <span
                  aria-hidden
                  className="size-2 shrink-0 rounded-full"
                  style={{ backgroundColor: typeColor(type, index) }}
                />
                {type.key === null
                  ? t("holdings:other")
                  : t(getHoldingTypeTranslationKey(type.key), { defaultValue: type.fallbackLabel })}
                <span className="text-foreground font-medium tabular-nums">
                  {formatting.formatPercent(type.share, { digits: 0 })}
                </span>
              </li>
            ))}
          </ul>
        </div>
      )}
    </section>
  );
}

function typeColor(type: { key: string | null }, index: number): string {
  return type.key === null ? "var(--chart-stone)" : chartSliceColor(index);
}

interface StatProps {
  label: string;
  isLoading: boolean;
  detail?: ReactNode;
  children: ReactNode;
}

function Stat({ label, isLoading, detail, children }: StatProps) {
  return (
    <Card className="min-w-0 px-4 py-3">
      <p className="text-muted-foreground truncate text-xs">{label}</p>
      {isLoading ? (
        <Skeleton className="mt-2 h-6 w-24" />
      ) : (
        <div className="mt-1 flex flex-wrap items-baseline gap-x-2 text-lg font-semibold tracking-tight tabular-nums md:text-xl">
          {children}
          {detail}
        </div>
      )}
    </Card>
  );
}
