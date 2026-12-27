import { DashboardPage } from "@/components/page/dashboard-page";
import { PrivacyToggle } from "@/components/privacy-toggle";
import { useSettingsContext } from "@/lib/settings-provider";
import Balance from "@/pages/dashboard/balance";
import { Icons, Skeleton, buttonVariants } from "@wealthfolio/ui";
import { Card } from "@wealthfolio/ui/components/ui/card";
import {
  Empty,
  EmptyDescription,
  EmptyHeader,
  EmptyMedia,
  EmptyTitle,
} from "@wealthfolio/ui/components/ui/empty";
import { useTranslation } from "react-i18next";
import { Link } from "react-router-dom";
import { BankAccountList } from "./bank-account-list";
import { useBankAccounts } from "./use-bank-accounts";

export default function BankingPage() {
  const { t } = useTranslation();
  const { settings } = useSettingsContext();
  const { accounts, totalBase, isLoading } = useBankAccounts();

  return (
    <DashboardPage
      title={t("common:nav.bank_accounts")}
      actions={
        <Link
          to="/settings/accounts"
          className={buttonVariants({ variant: "secondary", size: "sm" })}
        >
          {t("common:component.manage_accounts")}
        </Link>
      }
    >
      <div className="space-y-6 px-4 pt-2 pb-[calc(var(--mobile-nav-total-offset)+1rem)] md:px-6 md:pb-6 lg:px-8">
        {!isLoading && accounts.length === 0 ? (
          <Empty>
            <EmptyHeader>
              <EmptyMedia variant="icon">
                <Icons.Building />
              </EmptyMedia>
              <EmptyTitle>{t("dashboard:overview.no_bank_accounts")}</EmptyTitle>
              <EmptyDescription>
                {t("dashboard:overview.no_bank_accounts_description")}
              </EmptyDescription>
            </EmptyHeader>
          </Empty>
        ) : (
          <>
            <div>
              <p className="text-muted-foreground text-sm font-medium">{t("common:total")}</p>
              <div className="flex items-center gap-2">
                <Balance
                  isLoading={isLoading}
                  isUnavailable={totalBase === null}
                  targetValue={totalBase ?? 0}
                  currency={settings?.baseCurrency ?? "USD"}
                  displayCurrency
                />
                <PrivacyToggle variant="ghost" />
              </div>
            </div>
            <Card className="overflow-hidden">
              {isLoading ? (
                <Skeleton className="h-40 w-full" />
              ) : (
                <BankAccountList accounts={accounts} />
              )}
            </Card>
          </>
        )}
      </div>
    </DashboardPage>
  );
}
