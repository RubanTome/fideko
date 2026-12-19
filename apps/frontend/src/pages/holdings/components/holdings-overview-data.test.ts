import { HoldingType } from "@/lib/constants";
import type { Holding } from "@/lib/types";
import { describe, expect, it } from "vitest";
import { getHoldingsOverview } from "./holdings-overview-data";

function security(type: string | null, base: number | null, extra: Partial<Holding> = {}): Holding {
  return {
    id: `${type}-${base}`,
    holdingType: HoldingType.SECURITY,
    marketValue: { local: base, base },
    unrealizedGain: { local: 999, base: 10 },
    costBasis: { local: 999, base: 100 },
    dayChange: { local: 999, base: -2 },
    prevCloseValue: { local: 999, base: 200 },
    instrument: type ? { classifications: { assetType: { key: type, name: type } } } : null,
    ...extra,
  } as unknown as Holding;
}

function cash(base: number): Holding {
  return {
    id: "cash",
    holdingType: HoldingType.CASH,
    marketValue: { local: base, base },
  } as unknown as Holding;
}

describe("getHoldingsOverview", () => {
  it("totals base-currency figures, leaving cash out of the gains", () => {
    const overview = getHoldingsOverview([security("ETF", 300), security("STOCK", 100), cash(100)]);

    expect(overview).toMatchObject({
      value: 500,
      unrealizedGain: 20,
      unrealizedGainPct: 0.1,
      dayChange: -4,
      dayChangePct: -0.01,
      cash: 100,
      cashShare: 0.2,
    });
    expect(overview.types.map((type) => type.share)).toEqual([0.6, 0.2, 0.2]);
  });

  it("gives no total rather than a partial one when a holding lacks the figure", () => {
    const overview = getHoldingsOverview([
      security("ETF", 300),
      security("STOCK", null, { dayChange: null }),
    ]);

    expect(overview.value).toBeNull();
    expect(overview.dayChange).toBeNull();
    expect(overview.dayChangePct).toBeNull();
    expect(overview.unrealizedGain).toBe(20);
    expect(overview.types).toEqual([]);
  });

  it("groups small and unclassified types, and skips short positions", () => {
    const overview = getHoldingsOverview([
      ...["A", "B", "C", "D", "E"].map((type, i) => security(type, 50 - i * 10)),
      security(null, 50),
      security("SHORT", -40),
    ]);

    expect(overview.types.map((type) => type.key)).toEqual(["A", "B", "C", "D", null]);
    expect(overview.types.at(-1)?.share).toBeCloseTo(0.3);
  });

  it("has no percentage without a positive cost", () => {
    const overview = getHoldingsOverview([
      security("ETF", 10, { costBasis: { local: 0, base: 0 } }),
    ]);

    expect(overview.unrealizedGainPct).toBeNull();
  });
});
