import { SyncStatusIcon } from "@/features/wealthfolio-connect/components/sync-status-icon";
import { useAggregatedSyncStatus } from "@/features/wealthfolio-connect/hooks";
import { formatDistanceToNow } from "@/lib/utils";
import { useLocalizationSettings } from "@wealthfolio/ui";
import { Tooltip, TooltipContent, TooltipTrigger } from "@wealthfolio/ui/components/ui/tooltip";
import { cn } from "@wealthfolio/ui/lib/utils";
import { useTranslation } from "react-i18next";
import { Link, useLocation } from "react-router-dom";
import { isPathActive } from "./app-navigation";
import { activeRowClass, rowClass } from "./sidebar-row";

interface ConnectNavItemProps {
  collapsed: boolean;
}

export function ConnectNavItem({ collapsed }: ConnectNavItemProps) {
  const localizationSettings = useLocalizationSettings();

  const { t } = useTranslation();
  const location = useLocation();
  const { status, lastSyncTime } = useAggregatedSyncStatus();
  const isActive = isPathActive(location.pathname, "/connect");

  const tooltipContent =
    status === "restoring"
      ? t("connect:session.restoring", { defaultValue: "Restoring Connect…" })
      : status === "unavailable"
        ? t("connect:session.unavailable", { defaultValue: "Connect is temporarily unavailable" })
        : status === "subscription_required"
          ? t("connect:subscription.syncPausedTooltip")
          : lastSyncTime
            ? t("common:layout.connect_last_synced", {
                time: formatDistanceToNow(new Date(lastSyncTime), localizationSettings, {
                  addSuffix: true,
                }),
              })
            : t("common:connect");

  return (
    <Tooltip>
      <TooltipTrigger
        render={
          <Link
            to="/connect"
            title={tooltipContent}
            aria-label={
              status === "subscription_required" ||
              status === "restoring" ||
              status === "unavailable"
                ? `${t("common:connect")}: ${tooltipContent}`
                : undefined
            }
            aria-current={isActive ? "page" : undefined}
            className={cn(rowClass, isActive && activeRowClass, collapsed && "justify-center px-0")}
          />
        }
      >
        <span aria-hidden="true">
          <SyncStatusIcon status={status} className="size-[1.125rem]" />
        </span>
        <span className={cn(collapsed && "sr-only")}>{t("common:connect")}</span>
      </TooltipTrigger>
      <TooltipContent side="inline-end">{tooltipContent}</TooltipContent>
    </Tooltip>
  );
}
