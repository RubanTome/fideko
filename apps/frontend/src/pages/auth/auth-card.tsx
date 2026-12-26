import { cardSurfaceClassName } from "@wealthfolio/ui/components/ui/card";
import type { ReactNode } from "react";
import { cn } from "@/lib/utils";
import { DEFAULT_THEME_ID } from "@/themes/themes";

/** One centred card for signing in, before any account's settings are known. */
export function AuthCard({
  title,
  description,
  children,
}: {
  title: string;
  description: string;
  children: ReactNode;
}) {
  // A new device has no saved theme yet: start from the default one.
  const root = document.documentElement;
  if (!root.dataset.theme) root.dataset.theme = DEFAULT_THEME_ID;
  return (
    <main className="bg-background text-foreground h-dvh overflow-y-auto font-sans">
      <div className="flex min-h-full flex-col items-center justify-center gap-6 px-4 py-10">
        <img src="/logo-vantage.png" alt="Fideko" className="size-16" />
        <section className={cn(cardSurfaceClassName, "w-full max-w-md! space-y-6 p-6 sm:p-8")}>
          <header className="space-y-1.5 text-center">
            <h1 className="text-2xl font-semibold tracking-tight">{title}</h1>
            <p className="text-muted-foreground text-sm text-balance">{description}</p>
          </header>
          {children}
        </section>
      </div>
    </main>
  );
}
