import { getDynamicNavItems, subscribeToNavigationUpdates } from "@/addons/addons-runtime-context";
import { Icons } from "@wealthfolio/ui/components/ui/icons";
import { useEffect, useMemo, useState, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { getAddonNavPinKey, useAddonNavigationPins } from "./addon-navigation-pins";

/** Sidebar group a primary destination belongs to. */
export type NavSection = "daily" | "wealth" | "investments" | "planning";

export interface NavLink {
  id?: string;
  title: string;
  section?: NavSection;
  href: string;
  icon?: ReactNode;
  keywords?: string[];
  /** One of the few destinations the phone's bar keeps one tap away. */
  inPhoneBar?: boolean;
  label?: string; // Optional descriptive label for launcher/search
}

export interface NavigationProps {
  primary: NavLink[];
  secondary?: NavLink[];
  addons?: NavLink[];
  addonMenuItems?: NavLink[];
  pinnedAddons?: NavLink[];
  setAddonPinned?: (item: NavLink, pinned: boolean) => void;
}

type TFunction = ReturnType<typeof useTranslation>["t"];

function buildStaticNavigation(t: TFunction): NavigationProps {
  return {
    primary: [
      {
        icon: <Icons.Home className="size-6" />,
        title: t("common:nav.overview"),
        href: "/overview",
        keywords: ["home", "overview", "summary", "dashboard"],
        inPhoneBar: true,
      },
      {
        icon: <Icons.Receipt className="size-6" />,
        title: t("dashboard:tabs.spending"),
        href: "/cashflow",
        section: "daily",
        keywords: ["spending", "expenses", "income", "cash flow"],
        inPhoneBar: true,
      },
      {
        icon: <Icons.PiggyBank className="size-6" />,
        title: t("spending:budgetPage.heading"),
        href: "/spending/budget",
        section: "daily",
        keywords: ["budget", "limits", "categories"],
      },
      {
        icon: <Icons.Calendar className="size-6" />,
        title: t("spending:recurring.menu"),
        href: "/spending/recurring",
        section: "daily",
        keywords: ["subscriptions", "bills", "recurring", "salary", "rent"],
      },
      {
        icon: <Icons.FileText className="size-6" />,
        title: t("spending:year.title"),
        href: "/spending/year",
        section: "daily",
        keywords: ["year", "annual", "months", "table"],
      },
      {
        icon: <Icons.Folder className="size-6" />,
        title: t("documents:title"),
        href: "/documents",
        section: "daily",
        keywords: ["documents", "receipts", "invoices", "contracts", "files"],
      },
      {
        icon: <Icons.Wallet className="size-6" />,
        title: t("dashboard:tabs.net_worth"),
        href: "/net-worth",
        section: "wealth",
        keywords: ["net worth", "assets", "liabilities", "property", "loans"],
      },
      {
        icon: <Icons.Building className="size-6" />,
        title: t("common:nav.bank_accounts"),
        href: "/banking",
        section: "wealth",
        keywords: ["bank", "cash", "accounts", "credit card", "balance"],
      },
      {
        icon: <Icons.Insight className="size-6" />,
        title: t("common:portfolio"),
        href: "/dashboard",
        section: "investments",
        keywords: ["investments", "dashboard", "performance"],
        inPhoneBar: true,
      },
      {
        icon: <Icons.Dashboard className="size-6" />,
        title: t("common:insights"),
        href: "/insights",
        section: "investments",
        keywords: ["insights", "Analytics"],
        label: t("common:nav.label_insights"),
      },
      {
        icon: <Icons.Holdings className="size-6" />,
        title: t("common:holdings"),
        href: "/holdings",
        section: "investments",
        keywords: ["Holdings", "portfolio", "assets", "positions", "stocks"],
        label: t("common:nav.label_holdings"),
      },
      {
        icon: <Icons.Activity className="size-6" />,
        title: t("common:activities"),
        href: "/activities",
        section: "investments",
        keywords: ["transactions", "trades", "history"],
        label: t("common:nav.label_activities"),
      },
      {
        icon: <Icons.Goals className="size-6" />,
        title: t("common:goals"),
        href: "/goals",
        section: "planning",
        keywords: ["goals", "fire", "retire", "retirement", "savings", "planner"],
        label: t("common:nav.label_goals"),
      },
      {
        icon: <Icons.Sparkles className="size-6" />,
        title: t("common:assistant"),
        href: "/assistant",
        section: "planning",
        keywords: ["ai", "assistant", "chat", "help", "ask"],
        label: t("common:nav.label_assistant"),
      },
    ],
    secondary: [
      {
        icon: <Icons.Settings className="size-6" />,
        title: t("common:settings"),
        href: "/settings",
        keywords: ["preferences", "config", "configuration"],
      },
    ],
  };
}

export function useNavigation() {
  const { t } = useTranslation();
  const staticNavigation = useMemo(() => buildStaticNavigation(t), [t]);
  const [dynamicItems, setDynamicItems] = useState<NavigationProps["addons"]>([]);
  const { hasConfiguredAddonPins, pinnedAddonIdSet, setAddonPinned, setPinnedAddonIds } =
    useAddonNavigationPins();

  // Subscribe to navigation updates from addons
  useEffect(() => {
    const updateDynamicItems = () => {
      const itemsFromRuntime = getDynamicNavItems();
      setDynamicItems(itemsFromRuntime);
    };

    // Initial load
    updateDynamicItems();

    // Subscribe to updates
    const unsubscribe = subscribeToNavigationUpdates(updateDynamicItems);

    return () => {
      unsubscribe();
    };
  }, []);

  const primary = [...staticNavigation.primary];
  const addons = useMemo(() => dynamicItems ?? [], [dynamicItems]);

  useEffect(() => {
    if (hasConfiguredAddonPins || addons.length !== 1) {
      return;
    }

    const onlyAddonId = getAddonNavPinKey(addons[0]);
    setPinnedAddonIds((currentIds) =>
      currentIds.includes(onlyAddonId) ? currentIds : [...currentIds, onlyAddonId],
    );
  }, [addons, hasConfiguredAddonPins, setPinnedAddonIds]);

  const pinnedAddons = useMemo(
    () => addons.filter((item) => pinnedAddonIdSet.has(getAddonNavPinKey(item))),
    [addons, pinnedAddonIdSet],
  );
  const addonMenuItems = useMemo(
    () => addons.filter((item) => !pinnedAddonIdSet.has(getAddonNavPinKey(item))),
    [addons, pinnedAddonIdSet],
  );
  const navigation: NavigationProps = {
    primary,
    secondary: staticNavigation.secondary,
    addons,
    addonMenuItems,
    pinnedAddons,
    setAddonPinned,
  };

  return navigation;
}

export function isPathActive(pathname: string, href: string): boolean {
  if (!href) {
    return false;
  }

  const ensureLeadingSlash = href.startsWith("/") ? href : `/${href}`;
  const normalize = (value: string) => {
    if (value.length > 1 && value.endsWith("/")) {
      return value.slice(0, -1);
    }
    return value;
  };

  const normalizedHref = normalize(ensureLeadingSlash);
  const normalizedPath = normalize(pathname);

  if (normalizedHref === "/") {
    return normalizedPath === "/";
  }

  if (normalizedHref === "/overview" && normalizedPath === "/") {
    return true;
  }

  return normalizedPath === normalizedHref || normalizedPath.startsWith(`${normalizedHref}/`);
}
