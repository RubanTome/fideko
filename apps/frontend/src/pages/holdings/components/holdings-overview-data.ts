import { HoldingType } from "@/lib/constants";
import type { Holding } from "@/lib/types";
import { getHoldingTypeFilterOption } from "./holdings-type-filter";

const MAX_TYPES = 4;

export interface HoldingsTypeShare {
  /** Type key, or null for the remainder: small types and unclassified holdings. */
  key: string | null;
  fallbackLabel: string;
  /** Share of the positive values, 0 to 1. */
  share: number;
}

export interface HoldingsOverviewData {
  /** Base-currency totals; null when a holding lacks the figure, so none is partial. */
  value: number | null;
  unrealizedGain: number | null;
  unrealizedGainPct: number | null;
  dayChange: number | null;
  dayChangePct: number | null;
  cash: number | null;
  cashShare: number | null;
  types: HoldingsTypeShare[];
}

function sumOrNull(values: (number | null | undefined)[]): number | null {
  let total = 0;
  for (const value of values) {
    if (value == null) return null;
    total += value;
  }
  return total;
}

function ratioOrNull(value: number | null, base: number | null): number | null {
  return value !== null && base !== null && base > 0 ? value / base : null;
}

/** Totals and type split of open holdings, all in the base currency. */
export function getHoldingsOverview(openHoldings: Holding[]): HoldingsOverviewData {
  const isCash = (holding: Holding) => holding.holdingType === HoldingType.CASH;
  const securities = openHoldings.filter((holding) => !isCash(holding));

  const value = sumOrNull(openHoldings.map((h) => h.marketValue?.base));
  const cash = sumOrNull(openHoldings.filter(isCash).map((h) => h.marketValue?.base));
  const unrealizedGain = sumOrNull(securities.map((h) => h.unrealizedGain?.base));
  const dayChange = sumOrNull(securities.map((h) => h.dayChange?.base));

  return {
    value,
    unrealizedGain,
    unrealizedGainPct: ratioOrNull(
      unrealizedGain,
      sumOrNull(securities.map((h) => h.costBasis?.base)),
    ),
    dayChange,
    dayChangePct: ratioOrNull(dayChange, sumOrNull(securities.map((h) => h.prevCloseValue?.base))),
    cash,
    cashShare: ratioOrNull(cash, value),
    types: value === null ? [] : getTypeShares(openHoldings),
  };
}

function getTypeShares(holdings: Holding[]): HoldingsTypeShare[] {
  const byType = new Map<string, { fallbackLabel: string; value: number }>();
  let total = 0;
  for (const holding of holdings) {
    const value = holding.marketValue?.base ?? 0;
    // A short position or an overdraft has no width on a bar of shares.
    if (value <= 0) continue;
    total += value;
    const option = getHoldingTypeFilterOption(holding, "");
    if (!option) continue;
    const entry = byType.get(option.value) ?? { fallbackLabel: option.fallbackLabel, value: 0 };
    entry.value += value;
    byType.set(option.value, entry);
  }
  if (total === 0) return [];

  const shares = [...byType]
    .map(([key, entry]) => ({
      key,
      fallbackLabel: entry.fallbackLabel,
      share: entry.value / total,
    }))
    .sort((a, b) => b.share - a.share)
    .slice(0, MAX_TYPES);
  const rest = 1 - shares.reduce((sum, type) => sum + type.share, 0);
  return rest > 1e-6 ? [...shares, { key: null, fallbackLabel: "", share: rest }] : shares;
}
