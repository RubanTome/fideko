// Interactive Brokers (Flex Web Service) Commands
import { invoke } from "./platform";

export interface IbkrAccountLink {
  ibkrAccountId: string;
  accountId: string;
}

export interface IbkrSkippedRecords {
  label: string;
  count: number;
}

export interface IbkrAccountSyncResult {
  ibkrAccountId: string;
  accountId: string;
  activitiesUpserted: number;
  assetsCreated: number;
  needsReview: number;
  beforeStartDate: number;
  skipped: IbkrSkippedRecords[];
  /** Previously imported activities removed because IBKR cancelled their trade. */
  activitiesRemoved: number;
  /** Public error code when this account's import failed. */
  error: string | null;
}

/** Amounts and quantities are normalized decimal strings; difference = Wealthfolio - IBKR. */
export interface IbkrCashDifference {
  currency: string;
  ibkr: string;
  wealthfolio: string;
  difference: string;
}

export interface IbkrPositionDifference {
  symbol: string;
  ibkr: string;
  wealthfolio: string;
  difference: string;
}

export interface IbkrReconciliation {
  ibkrAccountId: string;
  /** "unverified": the comparison could not run; never treat it as a match. */
  status: "matched" | "mismatched" | "unverified";
  /** Every currency held on either side. */
  cash: IbkrCashDifference[];
  /** Differences only. */
  positions: IbkrPositionDifference[];
}

export interface IbkrFlexSyncResult {
  syncedAt: string;
  accounts: IbkrAccountSyncResult[];
  unlinkedIbkrAccountIds: string[];
  /** Public error code when the statement could not be downloaded. */
  error: string | null;
  /** One entry per linked account processed; empty when the sync failed before the import. */
  reconciliation: IbkrReconciliation[];
}

export interface IbkrFlexStatus {
  hasToken: boolean;
  queryId: string | null;
  /** YYYY-MM-DD */
  startDate: string | null;
  accountLinks: IbkrAccountLink[];
  lastSync: IbkrFlexSyncResult | null;
  /** Sync on a schedule while the app or server runs. */
  autoSync: boolean;
}

export interface IbkrFlexConfigUpdate {
  /** A new token; omitted keeps the stored one. Never read back. */
  token?: string;
  queryId: string | null;
  startDate: string | null;
  accountLinks: IbkrAccountLink[];
  autoSync: boolean;
}

export interface IbkrFlexConnectionTest {
  ibkrAccountIds: string[];
  fromDate: string | null;
  toDate: string | null;
}

export const getIbkrFlexStatus = async (): Promise<IbkrFlexStatus> => {
  return invoke<IbkrFlexStatus>("get_ibkr_flex_status");
};

export const updateIbkrFlexConfig = async (
  config: IbkrFlexConfigUpdate,
): Promise<IbkrFlexStatus> => {
  return invoke<IbkrFlexStatus>("update_ibkr_flex_config", { config });
};

export const deleteIbkrFlexToken = async (): Promise<void> => {
  return invoke<void>("delete_ibkr_flex_token");
};

export const testIbkrFlexConnection = async (): Promise<IbkrFlexConnectionTest> => {
  return invoke<IbkrFlexConnectionTest>("test_ibkr_flex_connection");
};

export const syncIbkrFlex = async (): Promise<IbkrFlexSyncResult> => {
  return invoke<IbkrFlexSyncResult>("sync_ibkr_flex");
};
