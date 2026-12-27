import { DashboardPage } from "@/components/page/dashboard-page";
import { useSpendingSettings } from "@/features/spending/hooks/use-spending-settings";
import { AlternativeAssetKind } from "@/lib/types";
import { AlternativeAssetQuickAddModal } from "@/pages/asset/alternative-assets/components";
import { DashboardActions } from "@/pages/dashboard/dashboard-actions";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { NetWorthContent } from "./net-worth-content";

/** What the quick-add dialog opens with; a mortgage comes linked to its property. */
interface QuickAdd {
  kind?: AlternativeAssetKind;
  linkedAssetId?: string;
  liabilityType?: string;
  name?: string;
}

export default function NetWorthPage() {
  const { t } = useTranslation();
  const { isEnabled: spendingEnabled } = useSpendingSettings();
  const [quickAdd, setQuickAdd] = useState<QuickAdd | null>(null);

  return (
    <>
      <DashboardPage
        title={t("dashboard:tabs.net_worth")}
        actions={
          <DashboardActions
            spendingEnabled={spendingEnabled}
            view="net-worth"
            onAddAsset={() => setQuickAdd({})}
            onAddLiability={() => setQuickAdd({ kind: AlternativeAssetKind.LIABILITY })}
          />
        }
      >
        <NetWorthContent />
      </DashboardPage>
      <AlternativeAssetQuickAddModal
        open={quickAdd !== null}
        onOpenChange={(open) => {
          if (!open) setQuickAdd(null);
        }}
        defaultKind={quickAdd?.kind}
        linkedAssetId={quickAdd?.linkedAssetId}
        defaultLiabilityType={quickAdd?.liabilityType}
        defaultName={quickAdd?.name}
        onOpenLiabilityQuickAdd={(propertyId, _purchaseDate, propertyName) =>
          setQuickAdd({
            kind: AlternativeAssetKind.LIABILITY,
            linkedAssetId: propertyId,
            liabilityType: "mortgage",
            name: propertyName ? `${propertyName} Mortgage` : undefined,
          })
        }
      />
    </>
  );
}
