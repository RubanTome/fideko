import { cn } from "@/lib/utils";

export function SegmentedToggle({
  items,
  value,
  onChange,
  ariaLabel,
}: {
  items: { value: string; label: string }[];
  value: string;
  onChange: (v: string) => void;
  /** A11y label for the group — without this, screen readers announce two
   *  unrelated buttons instead of a single logical control. */
  ariaLabel?: string;
}) {
  return (
    <div
      role="group"
      aria-label={ariaLabel}
      className="bg-card/40 border-border/60 inline-flex max-w-full items-center gap-0.5 rounded-full border p-0.5"
    >
      {items.map((it) => {
        const active = it.value === value;
        return (
          <button
            key={it.value}
            type="button"
            onClick={() => onChange(it.value)}
            aria-pressed={active}
            className={cn(
              "text-2xs rounded-full px-2.5 py-0.5 font-medium transition-colors",
              active
                ? "bg-background text-foreground shadow-xs"
                : "text-muted-foreground hover:text-foreground",
            )}
          >
            {it.label}
          </button>
        );
      })}
    </div>
  );
}
