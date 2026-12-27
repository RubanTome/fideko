import { isWeb } from "@/adapters";
import { isAppleDevice } from "@/lib/device-utils";
import { useAuth } from "@/context/auth-context";
import { ProfileMenu } from "@/features/profiles/profile-menu";
import { cn } from "@/lib/utils";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from "@wealthfolio/ui";
import { Button } from "@wealthfolio/ui/components/ui/button";
import { Icons } from "@wealthfolio/ui/components/ui/icons";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Link, useLocation } from "react-router-dom";
import {
  type NavLink,
  type NavSection,
  type NavigationProps,
  isPathActive,
} from "./app-navigation";
import { ConnectNavItem } from "./connect-nav-item";
import { resolveNavigationIcon } from "./navigation-icons";
import { activeRowClass, rowClass } from "./sidebar-row";

interface AppSidebarProps {
  navigation: NavigationProps;
}

const modKey = isAppleDevice() ? "⌘" : "Ctrl";

const SECTIONS: NavSection[] = ["daily", "wealth", "investments", "planning"];

export function AppSidebar({ navigation }: AppSidebarProps) {
  const { t } = useTranslation();
  const [collapsed, setCollapsed] = useState(false);
  const { logout, requiresAuth, userAccounts } = useAuth();
  const addonMenuItems = navigation?.addonMenuItems ?? navigation?.addons ?? [];
  const primary = navigation?.primary ?? [];
  const unsectioned = primary.filter((item) => !item.section);
  const sectionTitles: Record<NavSection, string> = {
    daily: t("common:nav.section_daily"),
    wealth: t("common:nav.section_wealth"),
    investments: t("common:nav.section_investments"),
    planning: t("common:nav.section_planning"),
  };

  return (
    <div
      className={cn(
        "hidden h-full shrink-0 p-2 transition-[width] duration-300 ease-in-out motion-reduce:transition-none md:flex",
        collapsed ? "w-[4.75rem]" : "w-sidebar",
      )}
      data-tauri-drag-region="true"
    >
      {/* A floating sheet of glass over the page, as on macOS: navigation is chrome,
          so it alone is glass while the content stays on solid surfaces. */}
      <div className="liquid-glass z-20 flex h-full w-full flex-col overflow-hidden rounded-[1.375rem]">
        <div
          data-tauri-drag-region="true"
          className="scrollbar-hide relative z-10 flex min-h-0 flex-1 flex-col overflow-y-auto"
        >
          <nav
            data-tauri-drag-region="true"
            aria-label={t("common:layout.sidebar")}
            className="flex shrink-0 flex-col gap-0.5 p-2.5 pt-4"
          >
            <div
              data-tauri-drag-region="true"
              className={cn(
                "draggable flex items-center gap-2.5 px-1.5 pb-4",
                collapsed && "justify-center px-0",
              )}
            >
              <Link
                to="/"
                aria-label={t("common:app_name")}
                className="focus-visible:ring-ring block shrink-0 rounded-full focus-visible:ring-2 focus-visible:outline-none"
              >
                <img className="size-8 rounded-full" aria-hidden="true" src="/logo.png" />
              </Link>
              <span
                className={cn(
                  "text-foreground text-lg font-semibold tracking-tight",
                  collapsed && "sr-only",
                )}
              >
                Fideko
              </span>
            </div>

            <button
              type="button"
              onClick={() => {
                // Trigger the launcher by dispatching Cmd/Ctrl+K
                const event = new KeyboardEvent("keydown", {
                  key: "k",
                  code: "KeyK",
                  keyCode: 75,
                  which: 75,
                  metaKey: true,
                  ctrlKey: true,
                  bubbles: true,
                  cancelable: true,
                });
                document.dispatchEvent(event);
              }}
              className={cn(
                rowClass,
                "text-muted-foreground mb-3",
                collapsed ? "justify-center px-0" : "bg-foreground/[0.06]",
              )}
              title={t("common:layout.search_shortcut", { shortcut: `${modKey}+K` })}
            >
              <span aria-hidden="true">
                <Icons.Search2 />
              </span>
              <span className={cn("flex-1 text-start", collapsed && "sr-only")}>
                {t("common:layout.search")}
              </span>
              {!collapsed && (
                <kbd className="text-2xs pointer-events-none font-sans font-medium opacity-80 select-none">
                  {modKey} K
                </kbd>
              )}
            </button>

            {unsectioned.map((item) => (
              <NavItem key={item.title} item={item} collapsed={collapsed} />
            ))}

            {SECTIONS.map((section) => {
              const items = primary.filter((item) => item.section === section);
              if (items.length === 0) return null;
              return (
                <div key={section} role="group" aria-label={sectionTitles[section]}>
                  <SectionTitle collapsed={collapsed}>{sectionTitles[section]}</SectionTitle>
                  <div className="flex flex-col gap-0.5">
                    {items.map((item) => (
                      <NavItem key={item.title} item={item} collapsed={collapsed} />
                    ))}
                    {section === "planning" &&
                      navigation?.pinnedAddons?.map((item) => (
                        <PinnedAddonNavItem
                          key={item.id ?? item.href}
                          item={item}
                          collapsed={collapsed}
                          onSetPinned={navigation.setAddonPinned}
                        />
                      ))}
                    {section === "planning" && addonMenuItems.length > 0 && (
                      <AddonsMenu
                        addons={addonMenuItems}
                        collapsed={collapsed}
                        onSetPinned={navigation.setAddonPinned}
                      />
                    )}
                  </div>
                </div>
              );
            })}
          </nav>
        </div>

        <div className="relative z-10 flex shrink-0 flex-col gap-0.5 p-2.5">
          <ConnectNavItem collapsed={collapsed} />
          {navigation?.secondary?.map((item) => (
            <NavItem key={item.title} item={item} collapsed={collapsed} />
          ))}
          {isWeb && requiresAuth && !userAccounts && (
            <button
              type="button"
              onClick={logout}
              className={cn(rowClass, collapsed && "justify-center px-0")}
              title={t("common:layout.logout")}
            >
              <span aria-hidden="true">
                <Icons.LogOut />
              </span>
              <span className={cn(collapsed && "sr-only")}>{t("common:layout.logout")}</span>
            </button>
          )}
          <div
            className={cn(
              "border-foreground/10 mt-1.5 flex items-center gap-1 border-t pt-2",
              collapsed ? "flex-col" : "justify-between",
            )}
          >
            <div className={cn("flex min-w-0", !collapsed && "flex-1")}>
              <ProfileMenu collapsed={collapsed} />
            </div>
            <Button
              title={t("common:layout.toggle_sidebar")}
              variant="ghost"
              size="icon"
              onClick={() => setCollapsed(!collapsed)}
              className="text-muted-foreground hover:bg-foreground/[0.06] rounded-full [&_svg]:size-[1.125rem]!"
              aria-label={
                collapsed ? t("common:layout.expand_sidebar") : t("common:layout.collapse_sidebar")
              }
            >
              <Icons.PanelLeftOpen
                className={cn(
                  "transition-transform duration-500 ease-in-out motion-reduce:transition-none",
                  collapsed ? "rtl:rotate-180" : "rotate-180 rtl:rotate-0",
                )}
              />
            </Button>
          </div>
        </div>
      </div>
    </div>
  );
}

function SectionTitle({ collapsed, children }: { collapsed: boolean; children: string }) {
  if (collapsed) {
    // Collapsed, a hairline keeps the groups apart and the title stays for screen readers.
    return (
      <div className="px-2 py-2.5">
        <div aria-hidden="true" className="bg-foreground/10 h-px" />
        <span className="sr-only">{children}</span>
      </div>
    );
  }
  return (
    <div className="text-muted-foreground text-2xs px-2.5 pt-4 pb-1 font-medium">{children}</div>
  );
}

interface PinnedAddonNavItemProps {
  item: NavLink;
  collapsed: boolean;
  onSetPinned?: (item: NavLink, pinned: boolean) => void;
}

function PinnedAddonNavItem({ item, collapsed, onSetPinned }: PinnedAddonNavItemProps) {
  const { t } = useTranslation();
  if (collapsed || !onSetPinned) {
    return <NavItem item={item} collapsed={collapsed} />;
  }

  return (
    <div className="group relative">
      <NavItem item={item} collapsed={collapsed} className="w-full pe-10" />

      <DropdownMenu>
        <DropdownMenuTrigger
          render={
            <Button
              type="button"
              variant="ghost"
              size="icon"
              className="hover:bg-accent pointer-events-none absolute end-1 top-1/2 z-10 h-8 w-8 -translate-y-1/2 rounded-full opacity-0 transition-opacity group-hover:pointer-events-auto group-hover:opacity-100 focus:pointer-events-auto focus:opacity-100"
              title={t("common:layout.addon_options", { name: item.title })}
              aria-label={t("common:layout.addon_options", { name: item.title })}
            />
          }
        >
          <Icons.MoreHorizontal className="h-4 w-4" />
        </DropdownMenuTrigger>
        <DropdownMenuContent side="bottom" align="start" className="w-48">
          <DropdownMenuItem onClick={() => onSetPinned(item, false)}>
            <Icons.PinOff className="me-2 h-4 w-4" />
            {t("common:layout.unpin_from_sidebar")}
          </DropdownMenuItem>
        </DropdownMenuContent>
      </DropdownMenu>
    </div>
  );
}

interface NavItemProps {
  item: NavLink;
  collapsed: boolean;
  className?: string;
  onClick?: () => void;
}

function NavItem({ item, collapsed, className, ...props }: NavItemProps) {
  const location = useLocation();
  const isActive = isPathActive(location.pathname, item.href);

  return (
    <Link
      key={item.title}
      to={item.href}
      title={item.title}
      aria-current={isActive ? "page" : undefined}
      {...props}
      className={cn(
        rowClass,
        isActive && activeRowClass,
        collapsed && "justify-center px-0",
        className,
      )}
    >
      <span aria-hidden="true">{resolveNavigationIcon(item.icon, "size-[1.125rem]")}</span>
      <span className={cn("truncate", collapsed && "sr-only")}>{item.title}</span>
    </Link>
  );
}

interface AddonsMenuProps {
  addons: NavLink[];
  collapsed: boolean;
  onSetPinned?: (item: NavLink, pinned: boolean) => void;
}

function AddonsMenu({ addons, collapsed, onSetPinned }: AddonsMenuProps) {
  const { t } = useTranslation();
  const location = useLocation();
  const [open, setOpen] = useState(false);
  const hasActiveAddon = addons.some((addon) => isPathActive(location.pathname, addon.href));

  return (
    <DropdownMenu open={open} onOpenChange={setOpen}>
      <DropdownMenuTrigger
        render={
          <button
            type="button"
            className={cn(
              rowClass,
              hasActiveAddon && activeRowClass,
              collapsed && "justify-center px-0",
            )}
          />
        }
      >
        <span aria-hidden="true">
          <Icons.Addons />
        </span>
        <span className={cn(collapsed && "sr-only")}>{t("common:addons")}</span>
      </DropdownMenuTrigger>
      <DropdownMenuContent
        side={collapsed ? "right" : "bottom"}
        align="start"
        className="w-max max-w-[calc(100vw-2rem)] min-w-56"
      >
        {addons.map((addon) => {
          const isActive = isPathActive(location.pathname, addon.href);
          const pinAddon = () => {
            onSetPinned?.(addon, true);
            setOpen(false);
          };

          return (
            <div
              key={addon.id ?? addon.href}
              className={cn(
                "hover:bg-accent focus-within:bg-accent group flex h-12 items-center rounded-sm transition-colors",
                isActive && "bg-secondary",
              )}
            >
              <DropdownMenuItem
                className="h-12 min-w-0 flex-1 gap-3 px-3 py-3 text-sm font-medium"
                render={<Link to={addon.href} onClick={() => setOpen(false)} />}
              >
                <span
                  aria-hidden="true"
                  className="flex size-5 shrink-0 items-center justify-center"
                >
                  {resolveNavigationIcon(addon.icon, "h-5 w-5")}
                </span>
                <span className="whitespace-nowrap">{addon.title}</span>
              </DropdownMenuItem>
              {onSetPinned && (
                <button
                  type="button"
                  className="hover:bg-background focus:bg-background group-hover:bg-background hover:ring-border focus:ring-border group-hover:ring-border me-1 flex size-8 shrink-0 items-center justify-center rounded-full opacity-0 transition-[background-color,box-shadow,opacity] outline-none group-hover:opacity-100 group-hover:ring-1 hover:ring-1 focus:opacity-100 focus:ring-1"
                  title={t("common:layout.pin_to_sidebar")}
                  aria-label={t("common:layout.pin_addon_to_sidebar", { name: addon.title })}
                  onMouseDown={(event) => {
                    event.preventDefault();
                    event.stopPropagation();
                    pinAddon();
                  }}
                  onClick={(event) => {
                    event.preventDefault();
                    event.stopPropagation();
                    pinAddon();
                  }}
                  onKeyDown={(event) => {
                    if (event.key !== "Enter" && event.key !== " ") {
                      return;
                    }

                    event.preventDefault();
                    event.stopPropagation();
                    pinAddon();
                  }}
                >
                  <Icons.Pin className="h-4 w-4" />
                </button>
              )}
            </div>
          );
        })}
      </DropdownMenuContent>
    </DropdownMenu>
  );
}
