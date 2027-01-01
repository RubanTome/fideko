import { useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router-dom";

import { DashboardCard } from "@/components/dashboard-card";
import { useTaxonomy } from "@/hooks/use-taxonomies";
import { getCategoryLabel } from "@/lib/taxonomy-labels";
import { cn } from "@/lib/utils";
import { Icons, PrivacyAmount, useNumberFormatting } from "@wealthfolio/ui";

import { usePeople } from "../hooks/use-people";
import { buildCashflowUrl } from "../lib/navigation";
import { buildPersonRows, UNCATEGORIZED_ID, type PersonRow } from "../lib/people-rows";
import type { PersonBreakdownRow } from "../types/report";
import { PersonDot } from "./person-dot";
import { SegmentedToggle } from "./segmented-toggle";

type Side = "spending" | "income";
const TAXONOMY: Record<Side, string> = {
  spending: "spending_categories",
  income: "income_sources",
};

interface ByPersonCardProps {
  breakdown: readonly PersonBreakdownRow[];
  currency: string;
  /** ISO dates of the shown period, carried by the links to the entries. */
  startDate?: string;
  endDate?: string;
  className?: string;
}

/** Spending or income of the period per person, each unfolding to categories. */
export function ByPersonCard({
  breakdown,
  currency,
  startDate,
  endDate,
  className,
}: ByPersonCardProps) {
  const { t } = useTranslation();
  const { people } = usePeople();
  const [side, setSide] = useState<Side>("spending");
  const { data: taxonomy } = useTaxonomy(TAXONOMY[side]);

  const categories = useMemo(
    () => new Map((taxonomy?.categories ?? []).map((category) => [category.id, category])),
    [taxonomy?.categories],
  );
  const rows = useMemo(
    () => buildPersonRows(breakdown, TAXONOMY[side], categories),
    [breakdown, side, categories],
  );
  const total = rows.reduce((sum, row) => sum + row.amount, 0);

  // Nothing to tell apart until someone has been added.
  if (people.length === 0) return null;

  return (
    <div className={className}>
      <DashboardCard
        title={t("spending:people.byPerson")}
        action={
          <SegmentedToggle
            ariaLabel={t("spending:people.byPersonView")}
            items={[
              { value: "spending", label: t("spending:tabContent.spentLabel") },
              { value: "income", label: t("common:income") },
            ]}
            value={side}
            onChange={(value) => setSide(value as Side)}
          />
        }
      >
        {rows.length === 0 ? (
          <p className="text-muted-foreground py-4 text-center text-sm">
            {t("spending:people.nothingInPeriod")}
          </p>
        ) : (
          <div className="space-y-1">
            {rows.map((row) => (
              <PersonBlock
                key={row.personId ?? "none"}
                row={row}
                total={total}
                currency={currency}
                person={people.find((person) => person.id === row.personId) ?? null}
                categoryLabel={(id) => {
                  const category = categories.get(id);
                  return category
                    ? getCategoryLabel(t, category.taxonomyId, category.id, category.name)
                    : t("spending:insightsPage.uncategorized");
                }}
                categoryColor={(id) => categories.get(id)?.color ?? null}
                hrefFor={(id) =>
                  buildCashflowUrl({
                    ...(id === UNCATEGORIZED_ID ? { status: "uncategorized" } : { categoryId: id }),
                    personId: row.personId,
                    startDate,
                    endDate,
                  })
                }
              />
            ))}
          </div>
        )}
      </DashboardCard>
    </div>
  );
}

function PersonBlock({
  row,
  total,
  currency,
  person,
  categoryLabel,
  categoryColor,
  hrefFor,
}: {
  row: PersonRow;
  total: number;
  currency: string;
  person: { name: string; color?: string | null } | null;
  categoryLabel: (id: string) => string;
  categoryColor: (id: string) => string | null;
  hrefFor: (id: string) => string;
}) {
  const { t } = useTranslation();
  const numberFormatting = useNumberFormatting();
  const [expanded, setExpanded] = useState(false);

  return (
    <div>
      <button
        type="button"
        onClick={() => setExpanded((value) => !value)}
        aria-expanded={expanded}
        className="hover:bg-muted/40 flex w-full items-center gap-2.5 rounded-md px-1 py-1.5 transition-colors"
      >
        <Icons.ChevronRight
          className={cn(
            "text-muted-foreground/70 h-3 w-3 shrink-0 transition-transform",
            expanded ? "rotate-90" : "rtl:rotate-180",
          )}
          aria-hidden="true"
        />
        <PersonDot person={person} />
        <span
          className={cn(
            "min-w-0 flex-1 truncate text-start text-sm font-medium",
            !person && "text-muted-foreground",
          )}
        >
          {person?.name ?? t("spending:people.noOne")}
        </span>
        {total > 0 && (
          <span className="text-muted-foreground w-12 text-end text-xs tabular-nums">
            {numberFormatting.formatPercent(row.amount / total, { digits: 0 })}
          </span>
        )}
        <span className="w-24 text-end text-sm font-semibold tabular-nums">
          <PrivacyAmount value={row.amount} currency={currency} />
        </span>
      </button>
      {expanded && (
        <div className="mt-0.5 space-y-0.5 ps-6">
          {row.categories.map((category) => (
            <Link
              key={category.id}
              to={hrefFor(category.id)}
              className="hover:bg-muted/40 flex items-center gap-2.5 rounded-md px-1 py-1 transition-colors"
            >
              <span
                className="block h-2 w-2 shrink-0 rounded-sm"
                style={{ backgroundColor: categoryColor(category.id) ?? "var(--muted-foreground)" }}
                aria-hidden="true"
              />
              <span className="min-w-0 flex-1 truncate text-xs">{categoryLabel(category.id)}</span>
              <span className="w-24 text-end text-xs font-medium tabular-nums">
                <PrivacyAmount value={category.amount} currency={currency} />
              </span>
            </Link>
          ))}
        </div>
      )}
    </div>
  );
}
