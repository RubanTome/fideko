import { DashboardPage } from "@/components/page/dashboard-page";
import { DashboardActions } from "@/pages/dashboard/dashboard-actions";
import { Spinner } from "@wealthfolio/ui";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { AddEntryMenu } from "../components/add-entry-menu";
import { SpendingSetupPrompt } from "../components/spending-setup-prompt";
import SpendingTabContent from "../components/spending-tab-content";
import { useSpendingSettings } from "../hooks/use-spending-settings";

/** Income and expenses. */
export default function CashFlowPage() {
  const { t } = useTranslation();
  const { isEnabled, isLoading } = useSpendingSettings();
  const [compareEnabled, setCompareEnabled] = useState(false);

  return (
    <DashboardPage
      title={t("dashboard:tabs.spending")}
      actions={
        isEnabled && (
          <>
            <AddEntryMenu />
            <DashboardActions
              view="spending"
              compareEnabled={compareEnabled}
              onCompareToggle={() => setCompareEnabled((enabled) => !enabled)}
            />
          </>
        )
      }
    >
      {isLoading ? (
        <div className="flex justify-center p-12">
          <Spinner />
        </div>
      ) : isEnabled ? (
        <SpendingTabContent compareEnabled={compareEnabled} />
      ) : (
        <SpendingSetupPrompt />
      )}
    </DashboardPage>
  );
}
