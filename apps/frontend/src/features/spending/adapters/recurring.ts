import { invoke, logger } from "#platform";
import type { PlannedPayment, RecurringPayment, RecurringPaymentInput } from "../types/recurring";

export const listRecurringPayments = async (): Promise<RecurringPayment[]> => {
  try {
    return await invoke<RecurringPayment[]>("list_recurring_payments");
  } catch (e) {
    logger.error("Error listing recurring payments.");
    throw e;
  }
};

export const createRecurringPayment = async (
  input: RecurringPaymentInput,
): Promise<RecurringPayment> => {
  try {
    return await invoke<RecurringPayment>("create_recurring_payment", {
      input,
    });
  } catch (e) {
    logger.error("Error creating recurring payment.");
    throw e;
  }
};

export const updateRecurringPayment = async (
  id: string,
  input: RecurringPaymentInput,
): Promise<RecurringPayment> => {
  try {
    return await invoke<RecurringPayment>("update_recurring_payment", {
      id,
      input,
    });
  } catch (e) {
    logger.error("Error updating recurring payment.");
    throw e;
  }
};

/** Entries already recorded are kept. */
export const deleteRecurringPayment = async (id: string): Promise<void> => {
  try {
    return await invoke<void>("delete_recurring_payment", { id });
  } catch (e) {
    logger.error("Error deleting recurring payment.");
    throw e;
  }
};

/** Records the automatic payments that are due. Safe to call again: each is recorded once. */
export const recordDueRecurringPayments = async (): Promise<{
  recorded: number;
}> => {
  try {
    return await invoke<{ recorded: number }>("record_due_recurring_payments");
  } catch (e) {
    logger.error("Error recording due payments.");
    throw e;
  }
};

export const confirmRecurringPayment = async (
  id: string,
  dueDate: string,
  amount: number,
): Promise<RecurringPayment> => {
  try {
    return await invoke<RecurringPayment>("confirm_recurring_payment", {
      id,
      dueDate,
      amount: String(amount),
    });
  } catch (e) {
    logger.error("Error confirming recurring payment.");
    throw e;
  }
};

export const skipRecurringPayment = async (
  id: string,
  dueDate: string,
): Promise<RecurringPayment> => {
  try {
    return await invoke<RecurringPayment>("skip_recurring_payment", {
      id,
      dueDate,
    });
  } catch (e) {
    logger.error("Error skipping recurring payment.");
    throw e;
  }
};

export const getPlannedPayments = async (
  startDate: string,
  endDate: string,
): Promise<PlannedPayment[]> => {
  try {
    return await invoke<PlannedPayment[]>("get_planned_payments", {
      startDate,
      endDate,
    });
  } catch (e) {
    logger.error("Error planning recurring payments.");
    throw e;
  }
};
