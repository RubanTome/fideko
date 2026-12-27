import { DashboardCard } from "@/components/dashboard-card";
import { DashboardChartCard } from "@/components/dashboard-chart-card";
import { HealthStatusIndicator } from "@/components/health-status-icon";
import { DashboardPage } from "@/components/page/dashboard-page";
import { PrivacyToggle } from "@/components/privacy-toggle";
import { SpendingSetupPrompt } from "@/features/spending/components/spending-setup-prompt";
import { useSpendingReport } from "@/features/spending/hooks/use-spending-report";
import { useSpendingSettings } from "@/features/spending/hooks/use-spending-settings";
import { formatZonedDateKey } from "@/features/spending/lib/timezone";
import { useNetWorth, useNetWorthHistory } from "@/hooks/use-alternative-assets";
import { useIsMobileViewport } from "@/hooks/use-platform";
import { useSettingsContext } from "@/lib/settings-provider";
import { formatDateISO, parseLocalDate } from "@/lib/utils";
import { isValuationComplete } from "@/lib/valuation";
import { BankAccountList } from "@/pages/banking/bank-account-list";
import { useBankAccounts } from "@/pages/banking/use-bank-accounts";
import Balance from "@/pages/dashboard/balance";
import { DashboardActions } from "@/pages/dashboard/dashboard-actions";
import { SavingGoals } from "@/pages/dashboard/goals";
import { deriveChange, parseHistory } from "@/pages/net-worth/components/utils";
import { NetWorthChart } from "@/pages/net-worth/net-worth-chart";
import { GainAmount, Skeleton } from "@wealthfolio/ui";
import { subYears } from "date-fns";
import { useMemo } from "react";
import { useTranslation } from "react-i18next";
import { CashFlowCard } from "./cash-flow-card";
import { overviewPeriods } from "./overview-periods";
import { TopExpensesCard } from "./top-expenses-card";
import { ViewAllLink } from "./view-all-link";
import { WealthCard } from "./wealth-card";

const MAX_BANK_ACCOUNTS = 5;

/** The home page: every part of the user's finances at a glance. */
export default function OverviewPage() {
  const { t } = useTranslation();
  const { settings } = useSettingsContext();
  const isMobile = useIsMobileViewport();
  const timezone = settings?.timezone;
  const today = formatZonedDateKey(new Date(), timezone);
  const yearAgo = formatDateISO(subYears(parseLocalDate(today), 1));

  const netWorthQuery = useNetWorth({ date: today });
  const historyQuery = useNetWorthHistory({ startDate: yearAgo, endDate: today });
  const history = useMemo(() => parseHistory(historyQuery.data), [historyQuery.data]);
  const change = deriveChange(
    history.map((point) => point.netWorth),
    false,
  );
  const netWorth = netWorthQuery.data;
  const currency = netWorth?.currency ?? settings?.baseCurrency ?? "USD";

  const { isEnabled: spendingEnabled, isLoading: isSpendingLoading } = useSpendingSettings();
  // Recomputed when the day changes, so the queries keep one key through the day.
  const periods = useMemo(() => overviewPeriods(new Date(), timezone), [timezone, today]);
  const monthReport = useSpendingReport(periods.month, spendingEnabled);
  const yearReport = useSpendingReport(periods.year, spendingEnabled);

  const bank = useBankAccounts();

  return (
    <DashboardPage
      title={t("common:nav.overview")}
      actions={<DashboardActions spendingEnabled={spendingEnabled} />}
    >
      <div className="flex min-h-full flex-col">
        <div className="px-4 pt-2 pb-4 md:px-6 lg:px-8">
          <p className="text-muted-foreground text-sm font-medium">
            {t("dashboard:tabs.net_worth")}
          </p>
          <div className="flex flex-wrap items-center gap-2">
            <Balance
              isLoading={netWorthQuery.isLoading}
              isUnavailable={
                netWorthQuery.isError ||
                (!!netWorth?.valueStatus && !isValuationComplete(netWorth.valueStatus))
              }
              targetValue={Number(netWorth?.netWorth ?? 0)}
              currency={currency}
              displayCurrency
              displayDecimal={false}
              compact={isMobile}
            />
            <PrivacyToggle variant="ghost" />
            <HealthStatusIndicator />
          </div>
          {history.length >= 2 && (
            <p className="flex items-center gap-2 text-sm">
              <GainAmount
                className="text-sm font-medium"
                value={change.amount}
                currency={currency}
                displayCurrency={false}
              />
              <span className="text-muted-foreground">
                {t("dashboard:overview.over_12_months")}
              </span>
            </p>
          )}
        </div>

        {historyQuery.isLoading ? (
          <DashboardChartCard>
            <Skeleton className="h-full w-full" />
          </DashboardChartCard>
        ) : (
          historyQuery.data &&
          historyQuery.data.length > 1 && (
            <DashboardChartCard>
              <NetWorthChart data={historyQuery.data} />
            </DashboardChartCard>
          )
        )}

        <div className="grid grid-cols-1 items-start gap-6 px-4 pt-8 pb-[calc(var(--mobile-nav-total-offset)+1rem)] md:px-6 md:pb-6 lg:grid-cols-2 lg:px-8 lg:pb-8">
          {spendingEnabled ? (
            <>
              <CashFlowCard
                month={monthReport.data?.current}
                year={yearReport.data?.current}
                elapsedMonths={periods.elapsedMonths}
                currency={yearReport.data?.baseCurrency ?? currency}
                isLoading={monthReport.isLoading || yearReport.isLoading}
                isError={monthReport.isError || yearReport.isError}
              />
              <TopExpensesCard report={yearReport.data} isLoading={yearReport.isLoading} />
            </>
          ) : (
            !isSpendingLoading && (
              <DashboardCard title={t("common:nav.cash_flow")}>
                <SpendingSetupPrompt />
              </DashboardCard>
            )
          )}
          <WealthCard netWorth={netWorth} isLoading={netWorthQuery.isLoading} />
          <DashboardCard
            title={t("common:nav.bank_accounts")}
            action={<ViewAllLink to="/banking" />}
            padded={false}
            className="overflow-hidden"
          >
            {bank.isLoading ? (
              <Skeleton className="h-36 w-full" />
            ) : bank.accounts.length === 0 ? (
              <p className="text-muted-foreground px-4 py-8 text-center text-sm">
                {t("dashboard:overview.no_bank_accounts")}
              </p>
            ) : (
              <BankAccountList accounts={bank.accounts.slice(0, MAX_BANK_ACCOUNTS)} />
            )}
          </DashboardCard>
          <SavingGoals />
        </div>
      </div>
    </DashboardPage>
  );
}
