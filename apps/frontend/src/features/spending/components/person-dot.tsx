import { cn } from "@/lib/utils";

import type { Person } from "../types/person";

export function PersonDot({
  person,
  className,
}: {
  person: Pick<Person, "color"> | null;
  className?: string;
}) {
  return (
    <span
      className={cn("h-2.5 w-2.5 shrink-0 rounded-full", className)}
      style={{ backgroundColor: person?.color ?? "var(--muted-foreground)" }}
      aria-hidden="true"
    />
  );
}
