/** A subscription, bill or salary declared once. */
export interface RecurringPayment {
  id: string;
  name: string;
  accountId: string;
  isIncome: boolean;
  /** In the account's currency. */
  amount: string | number;
  taxonomyId?: string | null;
  categoryId?: string | null;
  personIds: string[];
  intervalMonths: number;
  /** ISO date due dates are counted from. */
  anchorDate: string;
  /** ISO date; null once the last payment is recorded. */
  nextDueDate?: string | null;
  endDate?: string | null;
  /** Recorded by itself on its date; otherwise the user confirms the amount. */
  autoRecord: boolean;
}

export interface RecurringPaymentInput extends Omit<
  RecurringPayment,
  "id" | "anchorDate" | "nextDueDate"
> {
  nextDueDate: string;
  /** The first payment, when it is already recorded and `nextDueDate` follows it. */
  anchorDate?: string;
}

/** A due date not recorded yet, in the base currency. */
export interface PlannedPayment {
  paymentId: string;
  date: string;
  isIncome: boolean;
  taxonomyId?: string | null;
  categoryId?: string | null;
  amount: number;
}
