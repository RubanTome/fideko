import { HealthStatusIndicator } from "@/components/health-status-icon";
import { DashboardPage } from "@/components/page/dashboard-page";
import { useSpendingSettings } from "@/features/spending/hooks/use-spending-settings";
import { Button } from "@wealthfolio/ui";
import { Card, CardContent, CardHeader } from "@wealthfolio/ui/components/ui/card";
import { Skeleton } from "@wealthfolio/ui/components/ui/skeleton";
import { useTranslation } from "react-i18next";
import { DashboardActions } from "./dashboard-actions";
import { DashboardContent } from "./dashboard-content";
import { DashboardPortfolioSelector } from "./dashboard-portfolio-selector";
import { useDashboardPortfolio } from "./use-dashboard-portfolio";

// Loading skeleton
const PageLoader = () => (
  <div className="flex h-full w-full flex-col space-y-4 p-4">
    <Card>
      <CardHeader className="space-y-2">
        <Skeleton className="h-8 w-3/4" />
        <Skeleton className="h-4 w-1/2" />
      </CardHeader>
      <CardContent className="space-y-4">
        <div className="grid gap-4 md:grid-cols-3">
          <Skeleton className="h-32 w-full" />
          <Skeleton className="h-32 w-full" />
          <Skeleton className="h-32 w-full" />
        </div>
        <Skeleton className="h-64 w-full" />
      </CardContent>
    </Card>
  </div>
);

/** The investments dashboard. */
export default function PortfolioPage() {
  const { t } = useTranslation();
  const dashboardPortfolio = useDashboardPortfolio();
  const { isEnabled: spendingEnabled } = useSpendingSettings();

  return (
    <DashboardPage
      title={t("dashboard:tabs.investments")}
      actions={
        <>
          <DashboardPortfolioSelector
            scope={dashboardPortfolio.scope}
            onSelect={dashboardPortfolio.setPortfolioId}
          />
          <DashboardActions spendingEnabled={spendingEnabled} />
        </>
      }
    >
      {dashboardPortfolio.isLoading ? (
        <PageLoader />
      ) : dashboardPortfolio.error ? (
        <div role="alert" className="space-y-3 p-6">
          <p>{t("dashboard:portfolio_filter.load_error")}</p>
          <div className="flex items-center gap-2">
            <Button variant="outline" onClick={() => void dashboardPortfolio.refetch()}>
              {t("common:retry")}
            </Button>
            <HealthStatusIndicator />
          </div>
        </div>
      ) : (
        <DashboardContent
          key={dashboardPortfolio.portfolio?.id ?? "all"}
          scope={dashboardPortfolio.scope}
          scopeLabel={dashboardPortfolio.portfolio?.name}
          accountIds={dashboardPortfolio.portfolio?.accountIds}
        />
      )}
    </DashboardPage>
  );
}
