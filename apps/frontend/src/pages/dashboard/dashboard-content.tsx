import { DashboardChartCard } from "@/components/dashboard-chart-card";
import { isValuationComplete } from "@/lib/valuation";
import { useTranslation } from "react-i18next";
import { formatZonedDateKey } from "@/features/spending/lib/timezone";
import { calculatePerformanceSummary } from "@/adapters";
import { HistoryChart } from "@/components/history-chart";
import { useHapticFeedback } from "@/hooks";
import { useCurrentValuation } from "@/hooks/use-current-account-valuations";
import { useHoldings } from "@/hooks/use-holdings";
import { HoldingsScopeNotice } from "@/components/holdings-scope-notice";
import { useValuationHistory } from "@/hooks/use-valuation-history";
import { HoldingType, isAlternativeAssetKind } from "@/lib/constants";
import { performancePeriodPnl, performanceSummaryReturn } from "@/lib/performance";
import { QueryKeys } from "@/lib/query-keys";
import { useSettingsContext } from "@/lib/settings-provider";
import { PortfolioUpdateTrigger } from "@/pages/dashboard/portfolio-update-trigger";
import { keepPreviousData, useQuery } from "@tanstack/react-query";
import type { TimePeriod as UITimePeriod } from "@wealthfolio/ui";
import { GainAmount, GainPercent, IntervalSelector } from "@wealthfolio/ui";
import { SpendingDatePicker } from "@/features/spending/components/spending-date-picker";
import { PeriodNavigation } from "@/features/spending/components/period-navigation";
import { Skeleton } from "@wealthfolio/ui/components/ui/skeleton";
import { format } from "date-fns";
import { useMemo } from "react";
import { HealthStatusIndicator } from "@/components/health-status-icon";
import { PrivacyToggle } from "@/components/privacy-toggle";
import type { AccountScope } from "@/lib/types";
import { accountScopeKey } from "@/pages/allocation-targets/components/target-scope";
import { AccountsSummary } from "./accounts-summary";
import Balance from "./balance";
import SavingGoals from "./goals";
import TopHoldings from "./top-holdings";
import { useDashboardPeriod } from "./use-dashboard-period";

function getDashboardChartMinDomainSpanRatio(period: UITimePeriod | null): number {
  switch (period) {
    case "1D":
    case "1W":
      return 0.035;
    case "1M":
    case "3M":
      return 0.08;
    case "6M":
    case "YTD":
    case "1Y":
      return 0.16;
    case "5Y":
    case "ALL":
      return 0.2;
    default:
      return 0.12;
  }
}

function getDashboardNetContributionMaxDomainSpanRatio(
  period: UITimePeriod | null,
): number | undefined {
  switch (period) {
    case "1D":
    case "1W":
      return undefined;
    case "1M":
    case "3M":
      return 1.4;
    case "6M":
    case "YTD":
    case "1Y":
      return 2.2;
    case "5Y":
    case "ALL":
      return 2.8;
    default:
      return 1.8;
  }
}

interface DashboardContentProps {
  scope?: AccountScope;
  scopeLabel?: string;
  accountIds?: string[];
}

export function DashboardContent({
  scope = { type: "all" },
  scopeLabel,
  accountIds,
}: DashboardContentProps) {
  const { t } = useTranslation();
  const { settings } = useSettingsContext();
  const todayISO = formatZonedDateKey(new Date(), settings?.timezone);
  const period = useDashboardPeriod(todayISO);
  const { code: selectedInterval, range: dateRange } = period;
  const isAllTime = selectedInterval === "ALL";

  const holdingsQuery = useHoldings(scope);
  const { holdings: allHoldings, isLoading: isHoldingsLoading } = holdingsQuery;
  const {
    currentValuation: portfolioCurrentValuation,
    isLoading: isCurrentValuationLoading,
    error: currentValuationError,
  } = useCurrentValuation(scope, { includeAccounts: true });
  const { triggerHaptic } = useHapticFeedback();

  // Filter holdings for display (exclude alternative assets and cash for TopHoldings)
  const holdings = useMemo(() => {
    if (!allHoldings) return [];
    return allHoldings.filter((h) => {
      // Exclude cash holdings from display
      if (h.holdingType === HoldingType.CASH) return false;
      // Exclude alternative assets from display
      if (h.assetKind && isAlternativeAssetKind(h.assetKind)) return false;
      return true;
    });
  }, [allHoldings]);

  const totalValue = portfolioCurrentValuation?.summary.totalValueBase ?? 0;

  const valuationHistoryRange = isAllTime ? undefined : dateRange;
  const { valuationHistory, isLoading: isValuationHistoryLoading } = useValuationHistory(
    valuationHistoryRange,
    scope,
  );

  const baseCurrency = settings?.baseCurrency ?? "USD";

  const startDate =
    !isAllTime && dateRange?.from ? format(dateRange.from, "yyyy-MM-dd") : undefined;
  const endDate = !isAllTime && dateRange?.to ? format(dateRange.to, "yyyy-MM-dd") : undefined;
  const datesReady = isAllTime || (!!startDate && !!endDate);

  const scopeKey = accountScopeKey(scope);
  const { data: portfolioPerformance, isLoading: isPortfolioPerformanceLoading } = useQuery({
    queryKey: [QueryKeys.PERFORMANCE_SUMMARY, "dashboard", scopeKey, startDate, endDate],
    queryFn: () =>
      calculatePerformanceSummary({
        itemType: "account",
        itemId: scope.type === "all" ? "portfolio:all" : scopeKey,
        startDate,
        endDate,
        filter: scope,
        profile: "dashboard",
      }),
    enabled: datesReady,
    placeholderData: keepPreviousData,
    staleTime: 30 * 1000,
    retry: 1,
  });

  const hasIncompleteHistory =
    valuationHistory?.some((point) => !isValuationComplete(point.valueStatus)) ?? false;
  const hasIncompletePeriod =
    ((endDate === undefined || endDate >= todayISO) &&
      !isValuationComplete(portfolioCurrentValuation?.summary.valueStatus)) ||
    hasIncompleteHistory;
  const gainLossAmount = hasIncompletePeriod ? null : performancePeriodPnl(portfolioPerformance);
  const simpleReturn = hasIncompletePeriod ? null : performanceSummaryReturn(portfolioPerformance);
  const isCurrentValuationUnavailable =
    !isCurrentValuationLoading &&
    (!isValuationComplete(portfolioCurrentValuation?.summary.valueStatus) ||
      (!portfolioCurrentValuation && Boolean(currentValuationError)));
  const portfolioSourceDataAsOf =
    portfolioCurrentValuation?.summary.sourceDataAsOf ??
    (!isCurrentValuationUnavailable
      ? valuationHistory?.[valuationHistory.length - 1]?.calculatedAt
      : undefined);

  const chartData = useMemo(() => {
    return (
      valuationHistory
        // A day the engine could not fully convert carries a partial value;
        // it is not plotted rather than drawn as if it were complete.
        ?.map((item) => ({
          isUnavailable: !isValuationComplete(item.valueStatus),
          date: item.valuationDate,
          totalValue: item.totalValueBase,
          netContribution: item.netContributionBase,
          currency: item.baseCurrency ?? baseCurrency,
        })) ?? []
    );
  }, [valuationHistory, baseCurrency]);

  const chartMinDomainSpanRatio = useMemo(
    () => getDashboardChartMinDomainSpanRatio(selectedInterval),
    [selectedInterval],
  );
  const chartNetContributionMaxDomainSpanRatio = useMemo(
    () => getDashboardNetContributionMaxDomainSpanRatio(selectedInterval),
    [selectedInterval],
  );

  return (
    <div className="flex min-h-full flex-col">
      <div className="px-4 pt-2 pb-4 md:px-6 lg:px-8">
        <div className="min-w-0">
          {scope.type === "portfolio" && scopeLabel && (
            <p className="text-muted-foreground mb-1 truncate text-xs" title={scopeLabel}>
              {scopeLabel}
            </p>
          )}
          <div
            className="flex max-w-full flex-wrap items-center gap-x-1"
            data-testid="dashboard-period-header"
          >
            <div
              className="text-muted-foreground text-sm font-medium"
              data-testid="dashboard-period-caption"
            >
              {t("dashboard:tabs.investments")} · {period.label}
            </div>
            <PeriodNavigation navigation={period.navigation} />
          </div>
          <div className="flex flex-wrap items-center gap-2">
            {period.isHistorical && (
              <span className="text-muted-foreground w-full text-xs">
                {t("common:currentValue")}
              </span>
            )}
            <PortfolioUpdateTrigger
              lastCalculatedAt={portfolioSourceDataAsOf}
              notices={portfolioCurrentValuation?.summary.warnings}
            >
              <Balance
                isLoading={isCurrentValuationLoading}
                isUnavailable={isCurrentValuationUnavailable}
                targetValue={totalValue}
                currency={baseCurrency}
                displayCurrency={true}
              />
            </PortfolioUpdateTrigger>
            <PrivacyToggle variant="ghost" />
            <HealthStatusIndicator />
          </div>
          <div className="text-md flex min-h-5 flex-wrap items-center gap-x-3">
            {isPortfolioPerformanceLoading ? (
              <div className="flex items-center gap-3">
                <Skeleton className="h-4 w-24" />
                <div className="border-secondary my-1 border-e pe-2" />
                <Skeleton className="h-4 w-16" />
              </div>
            ) : (
              <>
                {gainLossAmount == null ? (
                  <span className="text-muted-foreground text-sm font-medium">
                    {t("performance:not_available")}
                  </span>
                ) : (
                  <GainAmount
                    className="text-sm font-medium"
                    value={gainLossAmount}
                    currency={baseCurrency}
                    displayCurrency={false}
                  />
                )}
                {/* Stretch: the row centres its items, so an empty divider has no height. */}
                <div className="border-secondary my-1 self-stretch border-e pe-2" />
                {simpleReturn == null ? (
                  <span className="text-muted-foreground text-sm font-medium">
                    {t("performance:not_available")}
                  </span>
                ) : (
                  <GainPercent
                    className="text-sm font-medium"
                    value={simpleReturn}
                    animated={true}
                  />
                )}
              </>
            )}
            {period.isHistorical && (
              <span className="text-muted-foreground text-sm">
                {t("common:periodReturn", { period: period.label })}
              </span>
            )}
          </div>
        </div>
      </div>

      <div className="flex grow flex-col">
        <DashboardChartCard
          controls={
            valuationHistory && chartData.length > 0 ? (
              <>
                <IntervalSelector
                  className="w-auto"
                  onIntervalSelect={period.selectPreset}
                  onHaptic={triggerHaptic}
                  isLoading={isValuationHistoryLoading}
                  value={period.selectedPreset}
                />
                <SpendingDatePicker
                  customMonth={period.customMonth}
                  customRange={period.customRange}
                  customYear={period.customYear}
                  maxYear={period.maxYear}
                  onCustomYearChange={period.selectYear}
                  selectionLabel={
                    period.customMonth || period.customYear !== null ? period.label : undefined
                  }
                  maxMonth={period.maxMonth}
                  onCustomMonthChange={period.selectMonth}
                  onCustomRangeChange={period.selectRange}
                />
              </>
            ) : undefined
          }
        >
          <HistoryChart
            data={chartData}
            isLoading={isValuationHistoryLoading}
            scaleMode="fit-visible"
            minDomainSpanRatio={chartMinDomainSpanRatio}
            netContributionMaxDomainSpanRatio={chartNetContributionMaxDomainSpanRatio}
            color="var(--investments)"
          />
        </DashboardChartCard>

        {/* Columns follow the content area, not the window (the sidebar may be open): two
            once Accounts fits beside the holdings, three once the goals fit as well. */}
        <div className="@container grow px-4 pt-8 pb-[calc(var(--mobile-nav-total-offset)+1rem)] md:px-6 md:pb-6 lg:px-8 lg:pb-8">
          <div className="grid grid-cols-1 items-start gap-6 @min-[53rem]:grid-cols-2 @min-[66rem]:grid-cols-3">
            <div className="min-w-0">
              <AccountsSummary
                accountIds={accountIds}
                dateRange={dateRange}
                isAllTime={isAllTime}
                currentAccountValuations={portfolioCurrentValuation?.accounts}
                isLoadingCurrentValuations={isCurrentValuationLoading}
              />
            </div>
            <div className="min-w-0 space-y-6 @min-[66rem]:contents">
              <div className="min-w-0 space-y-6">
                <HoldingsScopeNotice {...holdingsQuery} />
                {(holdingsQuery.isComplete || isHoldingsLoading) && (
                  <TopHoldings
                    holdings={holdings}
                    isLoading={isHoldingsLoading}
                    baseCurrency={baseCurrency}
                  />
                )}
              </div>
              <SavingGoals />
            </div>
          </div>
        </div>
      </div>
    </div>
  );
}

export default DashboardContent;
