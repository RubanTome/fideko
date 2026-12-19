import { cn } from "@/lib/utils";
import { Icons, type Icon } from "@wealthfolio/ui/components/ui/icons";

const GOAL_TYPE_ICONS: Record<string, Icon> = {
  retirement: Icons.Target,
  education: Icons.Briefcase,
  home: Icons.Home,
  car: Icons.Car,
  wedding: Icons.Star,
  custom_save_up: Icons.Wallet,
};

/** A goal's type as an icon on an accent tile. */
export function GoalTypeTile({ type, className }: { type: string; className?: string }) {
  const TypeIcon = GOAL_TYPE_ICONS[type] ?? Icons.Target;
  return (
    <span
      aria-hidden
      className={cn(
        "bg-primary/15 text-primary flex size-11 shrink-0 items-center justify-center rounded-xl",
        className,
      )}
    >
      <TypeIcon className="size-5" />
    </span>
  );
}
