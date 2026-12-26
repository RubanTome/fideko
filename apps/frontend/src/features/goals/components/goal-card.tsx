import { formatZonedDateKey } from "@/features/spending/lib/timezone";
import { parseLocalDate } from "@/lib/utils";
import { useBalancePrivacy } from "@/hooks/use-balance-privacy";
import { useSettingsContext } from "@/lib/settings-provider";
import type { Goal } from "@/lib/types";
import {
  Badge,
  Card,
  cn,
  useAmountFormatting,
  type FormattingApi,
  useDateFormatting,
  useNumberFormatting,
} from "@wealthfolio/ui";
import { useTranslation } from "react-i18next";
import { Link } from "react-router-dom";
import { GoalTypeTile } from "./goal-type-tile";

type TFn = ReturnType<typeof useTranslation>["t"];

function formatTimeLeft(t: TFn, targetDate?: string, timezone?: string): string {
  if (!targetDate) return t("goals:card.no_deadline");
  const target = parseLocalDate(targetDate);
  const now = parseLocalDate(formatZonedDateKey(new Date(), timezone));
  if (!Number.isFinite(target.getTime())) return t("goals:card.no_deadline");
  if (target.getTime() <= now.getTime()) return t("goals:card.due");
  let months =
    (target.getFullYear() - now.getFullYear()) * 12 + (target.getMonth() - now.getMonth());
  if (target.getDate() < now.getDate()) months -= 1;
  if (months < 0) months = 0;
  const years = Math.floor(months / 12);
  const remMonths = months % 12;
  if (years === 0) return t("goals:card.months_left", { count: remMonths });
  if (remMonths === 0) return t("goals:card.years_left", { count: years });
  return t("goals:card.years_months_left", { years, months: remMonths });
}

function formatTargetDate(
  targetDate: string | undefined,
  formatting: Pick<FormattingApi, "formatCalendarDate">,
): string | null {
  if (!targetDate) return null;
  const value = targetDate.slice(0, 10);
  const formatted = formatting.formatCalendarDate(value, {
    month: "short",
    day: "numeric",
    year: "numeric",
  });
  return formatted === "-" ? null : formatted;
}

export function ProgressBar({ progress, fillClass }: { progress: number; fillClass: string }) {
  const pct = Math.max(0, Math.min(1, progress));
  return (
    <div className="bg-muted h-1.5 w-full overflow-hidden rounded-full">
      <div className={cn("h-full rounded-full", fillClass)} style={{ width: `${pct * 100}%` }} />
    </div>
  );
}

export function GoalCard({ goal }: { goal: Goal }) {
  const dateFormatting = useDateFormatting();
  const formatting = useAmountFormatting();
  const numberFormatting = useNumberFormatting();
  const { t } = useTranslation();
  const { isBalanceHidden } = useBalancePrivacy();
  const { settings } = useSettingsContext();

  const currency = settings?.baseCurrency ?? goal.currency ?? "USD";
  const hasCurrentValue = goal.summaryCurrentValue != null;
  const current = goal.summaryCurrentValue ?? 0;
  const target = goal.summaryTargetAmount ?? goal.targetAmount ?? 0;
  const progress = goal.summaryProgress ?? 0;
  const note = goal.description?.trim();

  const isAtRisk = goal.statusHealth === "at_risk";
  const isOffTrack = goal.statusHealth === "off_track";
  const isAchieved = goal.statusLifecycle === "achieved";

  // Only render the status badge for attention-worthy states.
  let pill: {
    label: string;
    variant: "success-subtle" | "destructive-subtle" | "warning-subtle";
  } | null = null;
  if (isAchieved) {
    pill = { label: t("goals:card.achieved"), variant: "success-subtle" };
  } else if (isOffTrack) {
    pill = { label: t("goals:card.off_track"), variant: "destructive-subtle" };
  } else if (isAtRisk) {
    pill = { label: t("goals:card.at_risk"), variant: "warning-subtle" };
  }

  const deadline = goal.targetDate ?? goal.projectedCompletionDate;
  const targetDateStr = formatTargetDate(deadline, dateFormatting);
  const timeLeftStr = formatTimeLeft(t, deadline, settings?.timezone);

  const remaining = Math.max(0, target - current);
  const hasRemaining = target > 0 && remaining > 0;

  const currentDisplay = isBalanceHidden
    ? "••••"
    : hasCurrentValue
      ? formatting.formatAmount(current, currency)
      : "N/A";
  const targetDisplay = isBalanceHidden
    ? "••••"
    : target > 0
      ? formatting.formatAmount(target, currency)
      : "—";
  const remainingDisplay = isBalanceHidden
    ? "••••"
    : !hasCurrentValue
      ? "N/A"
      : hasRemaining
        ? formatting.formatCompactAmount(remaining, currency)
        : "—";

  const progressPct = hasCurrentValue
    ? numberFormatting.formatPercent(progress, { digits: 1 })
    : "N/A";

  return (
    <Link to={`/goals/${goal.id}`} className="group block h-full rounded-xl">
      <Card className="group-hover:bg-muted/30 flex h-full flex-col gap-4 p-4 transition-colors">
        <div className="flex items-start gap-3">
          <GoalTypeTile type={goal.goalType} />
          <div className="min-w-0 flex-1">
            <h3 className="truncate text-base leading-tight font-semibold">{goal.title}</h3>
            <p className="text-muted-foreground mt-1 truncate text-sm">
              {targetDateStr ? `${targetDateStr} · ${timeLeftStr}` : timeLeftStr}
            </p>
          </div>
          {/* Only for attention-worthy states */}
          {pill && (
            <Badge variant={pill.variant} className="shrink-0">
              {pill.label}
            </Badge>
          )}
        </div>

        {note && <p className="text-muted-foreground line-clamp-2 text-sm">{note}</p>}

        <div className="mt-auto space-y-2.5">
          <div className="flex items-baseline justify-between gap-3">
            <div className="min-w-0">
              <span className="text-xl font-semibold tracking-tight tabular-nums">
                {currentDisplay}
              </span>{" "}
              <span className="text-muted-foreground text-xs">
                {t("goals:card.saved_of")} <span className="tabular-nums">{targetDisplay}</span>
              </span>
            </div>
            <span className="shrink-0 text-sm font-semibold tabular-nums">{progressPct}</span>
          </div>
          {hasCurrentValue && <ProgressBar progress={progress} fillClass="bg-primary" />}
          <p className="text-muted-foreground text-xs tabular-nums">
            {hasCurrentValue && !hasRemaining ? (
              t("goals:card.target_met")
            ) : (
              <>
                <span className="text-foreground font-medium">{remainingDisplay}</span>{" "}
                {t("goals:card.remaining")}
              </>
            )}
          </p>
        </div>
      </Card>
    </Link>
  );
}
