import { isSpendingAccountType } from "@/features/spending/lib/constants";
import { useAccounts } from "@/hooks/use-accounts";
import { useCurrentAccountValuations } from "@/hooks/use-current-account-valuations";
import type { Account } from "@/lib/types";
import { isValuationComplete } from "@/lib/valuation";
import { useMemo } from "react";

export interface BankAccount {
  account: Account;
  /** In the account's currency; null when it is not known. */
  balance: number | null;
}

/** Cash accounts and credit cards with their balances, and their total in base currency. */
export function useBankAccounts() {
  const { accounts: allAccounts, isLoading: isLoadingAccounts } = useAccounts();
  const accounts = useMemo(
    () => allAccounts.filter((account) => isSpendingAccountType(account.accountType)),
    [allAccounts],
  );
  const accountIds = useMemo(() => accounts.map((account) => account.id), [accounts]);
  const { currentAccountValuations: valuations, isLoading: isLoadingValuations } =
    useCurrentAccountValuations(accountIds);

  return useMemo(() => {
    const byId = new Map(valuations?.map((valuation) => [valuation.accountId, valuation]));
    const bankAccounts = accounts.map((account): BankAccount => {
      const valuation = byId.get(account.id);
      const isKnown = valuation && isValuationComplete(valuation.accountValueStatus);
      return { account, balance: isKnown ? valuation.totalValue : null };
    });
    const isTotalKnown = accounts.every((account) => {
      const valuation = byId.get(account.id);
      return valuation && isValuationComplete(valuation.valueStatus);
    });
    return {
      accounts: bankAccounts,
      totalBase: isTotalKnown
        ? accounts.reduce((sum, { id }) => sum + (byId.get(id)?.totalValueBase ?? 0), 0)
        : null,
      isLoading: isLoadingAccounts || isLoadingValuations,
    };
  }, [accounts, valuations, isLoadingAccounts, isLoadingValuations]);
}
