import { Icons, buttonVariants } from "@wealthfolio/ui";
import {
  Empty,
  EmptyContent,
  EmptyDescription,
  EmptyHeader,
  EmptyMedia,
  EmptyTitle,
} from "@wealthfolio/ui/components/ui/empty";
import { useTranslation } from "react-i18next";
import { Link } from "react-router-dom";

/** Shown where income and expenses would be while their tracking is off. */
export function SpendingSetupPrompt() {
  const { t } = useTranslation();
  return (
    <Empty>
      <EmptyHeader>
        <EmptyMedia variant="icon">
          <Icons.Receipt />
        </EmptyMedia>
        <EmptyTitle>{t("dashboard:overview.setup_title")}</EmptyTitle>
        <EmptyDescription>{t("dashboard:overview.setup_description")}</EmptyDescription>
      </EmptyHeader>
      <EmptyContent>
        <Link to="/settings/spending" className={buttonVariants({ size: "sm" })}>
          {t("dashboard:overview.setup_action")}
        </Link>
      </EmptyContent>
    </Empty>
  );
}
