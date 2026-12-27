import type { BankAccount } from "./use-bank-accounts";
import { Icons, PrivacyAmount } from "@wealthfolio/ui";
import { useTranslation } from "react-i18next";
import { Link } from "react-router-dom";

/** Bank accounts as divided rows, each with its balance in its own currency. */
export function BankAccountList({ accounts }: { accounts: BankAccount[] }) {
  const { t } = useTranslation();
  return (
    <ul className="divide-border/50 divide-y">
      {accounts.map(({ account, balance }) => (
        <li key={account.id}>
          <Link
            to={`/accounts/${account.id}`}
            className="hover:bg-muted/50 focus-visible:ring-ring flex items-center gap-3 px-4 py-3 transition-colors focus-visible:ring-2 focus-visible:outline-none focus-visible:ring-inset"
          >
            <span className="min-w-0 flex-1">
              <span className="block truncate text-sm font-semibold">{account.name}</span>
              <span className="text-muted-foreground block truncate text-xs">
                {[account.group, account.currency].filter(Boolean).join(" · ")}
              </span>
            </span>
            <span className="shrink-0 text-sm font-semibold tabular-nums">
              {balance === null ? (
                t("performance:not_available")
              ) : (
                <PrivacyAmount value={balance} currency={account.currency} />
              )}
            </span>
            <Icons.ChevronRight className="text-muted-foreground size-4 shrink-0 rtl:rotate-180" />
          </Link>
        </li>
      ))}
    </ul>
  );
}
