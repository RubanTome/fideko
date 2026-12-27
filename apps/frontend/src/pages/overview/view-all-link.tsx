import { Icons } from "@wealthfolio/ui";
import { useTranslation } from "react-i18next";
import { Link } from "react-router-dom";

export function ViewAllLink({ to }: { to: string }) {
  const { t } = useTranslation();
  return (
    <Link
      to={to}
      className="text-muted-foreground hover:bg-success-subtle inline-flex h-8 items-center rounded-md px-3 text-xs font-medium transition-colors"
    >
      {t("dashboard:view_all")}
      <Icons.ChevronRight className="ms-1 h-3 w-3 rtl:rotate-180" />
    </Link>
  );
}
