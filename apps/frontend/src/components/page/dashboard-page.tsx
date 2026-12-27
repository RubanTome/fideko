import { ExitFocusModeButton } from "@/pages/layouts/navigation/exit-focus-mode-button";
import type { ReactNode } from "react";
import { SwipablePage } from "./swipable-page";

interface DashboardPageProps {
  title: string;
  actions?: ReactNode;
  children: ReactNode;
}

/** Shell of the full-width dashboards: a floating header with the page's name and actions. */
export function DashboardPage({ title, actions, children }: DashboardPageProps) {
  return (
    <SwipablePage
      className="pt-0"
      views={[
        {
          value: "main",
          label: title,
          content: children,
          actions: (
            <>
              <ExitFocusModeButton />
              {actions}
            </>
          ),
        },
      ]}
      withPadding={false}
      withMobileNavOffset={false}
      mobileActionsPlacement="header"
    />
  );
}
