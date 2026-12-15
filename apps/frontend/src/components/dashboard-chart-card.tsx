import { Card } from "@wealthfolio/ui/components/ui/card";
import type { ReactNode } from "react";

interface DashboardChartCardProps {
  /** Period controls, at the end of the row above the chart (centred on phones). */
  controls?: ReactNode;
  /** Series legend, at the start of that row. */
  legend?: ReactNode;
  children: ReactNode;
}

/**
 * The main chart of a dashboard tab on one solid card, with its period controls
 * above it. The chart runs to the card's edges, so the card clips its corners.
 */
export function DashboardChartCard({ controls, legend, children }: DashboardChartCardProps) {
  return (
    <div className="px-4 pt-2 md:px-6 lg:px-8">
      <Card className="overflow-hidden">
        {(controls != null || legend != null) && (
          <div className="flex flex-wrap items-center justify-center gap-x-4 gap-y-2 px-3 pt-3 md:justify-between md:px-4">
            <div className="min-w-0">{legend}</div>
            <div className="flex max-w-full min-w-0 items-center gap-1.5">{controls}</div>
          </div>
        )}
        <div className="h-64 pt-4">{children}</div>
      </Card>
    </div>
  );
}
