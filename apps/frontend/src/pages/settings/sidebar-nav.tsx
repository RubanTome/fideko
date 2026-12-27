import { NavLink, useLocation } from "react-router-dom";
import { ReactNode } from "react";

import { cn } from "@/lib/utils";
import { activeRowClass, rowClass } from "@/pages/layouts/navigation/sidebar-row";

interface SidebarNavProps extends React.HTMLAttributes<HTMLElement> {
  items: {
    href: string;
    title: string;
    icon?: ReactNode;
  }[];
}

export function SidebarNav({ className, items, ...props }: SidebarNavProps) {
  const location = useLocation();

  return (
    <nav className={cn("flex flex-col space-y-0.5", className)} {...props}>
      {items.map((item) => (
        <NavLink
          key={item.href}
          to={item.href}
          className={cn(
            rowClass,
            // Inset, because the settings sidebar scrolls and would clip a ring drawn outside.
            "min-w-0 focus-visible:ring-inset",
            `${location.pathname}/`.includes(`${item.href}/`) && activeRowClass,
          )}
          title={item.title}
        >
          {item.icon && <span aria-hidden="true">{item.icon}</span>}
          <span className="min-w-0 flex-1 truncate text-start">{item.title}</span>
        </NavLink>
      ))}
    </nav>
  );
}
