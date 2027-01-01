import { useTranslation } from "react-i18next";

import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@wealthfolio/ui";

import { INTERVALS, intervalLabel } from "../lib/recurring";

interface IntervalSelectProps {
  /** Months between two payments; 0 for a single one. */
  value: number;
  onChange: (months: number) => void;
  /** Also offers "does not repeat". */
  withNever?: boolean;
}

/** How often a payment comes back. */
export function IntervalSelect({ value, onChange, withNever = false }: IntervalSelectProps) {
  const { t } = useTranslation();
  const months = [...(withNever ? [0] : []), ...INTERVALS];
  const items = months.map((count) => ({
    value: String(count),
    label: intervalLabel(t, count),
  }));
  return (
    <Select
      items={items}
      value={String(value)}
      onValueChange={(next) => next !== null && onChange(Number(next))}
    >
      <SelectTrigger aria-label={t("spending:recurring.frequency")}>
        <SelectValue />
      </SelectTrigger>
      <SelectContent>
        {items.map((item) => (
          <SelectItem key={item.value} value={item.value}>
            {item.label}
          </SelectItem>
        ))}
      </SelectContent>
    </Select>
  );
}
