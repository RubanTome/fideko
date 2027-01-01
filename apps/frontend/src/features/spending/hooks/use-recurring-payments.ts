import i18n from "i18next";
import { useEffect } from "react";
import { useMutation, useQuery, useQueryClient, type QueryClient } from "@tanstack/react-query";
import { toast } from "sonner";

import { QueryKeys } from "@/lib/query-keys";
import { useSettingsContext } from "@/lib/settings-provider";

import {
  confirmRecurringPayment,
  createRecurringPayment,
  deleteRecurringPayment,
  getPlannedPayments,
  listRecurringPayments,
  recordDueRecurringPayments,
  skipRecurringPayment,
  updateRecurringPayment,
} from "../adapters/recurring";
import { trackAccount } from "../adapters/settings";
import { invalidateSpendingCaches } from "../lib/invalidation";
import { formatZonedDateKey } from "../lib/timezone";
import type { PlannedPayment, RecurringPayment, RecurringPaymentInput } from "../types/recurring";
import { useSpendingSettings } from "./use-spending-settings";

const NO_PAYMENTS: RecurringPayment[] = [];
const NO_PLAN: PlannedPayment[] = [];

/** Today in the user's time zone, as YYYY-MM-DD. */
export function useTodayISO(): string {
  const { settings } = useSettingsContext();
  return formatZonedDateKey(new Date(), settings?.timezone);
}

export function useRecurringPayments() {
  const query = useQuery<RecurringPayment[], Error>({
    queryKey: [QueryKeys.SPENDING_RECURRING, "list"],
    queryFn: listRecurringPayments,
  });
  return {
    payments: query.data ?? NO_PAYMENTS,
    isLoading: query.isLoading,
    isError: query.isError,
  };
}

/** Payments still to come between two ISO dates, in the base currency. */
export function usePlannedPayments(startDate: string, endDate: string) {
  const query = useQuery<PlannedPayment[], Error>({
    queryKey: [QueryKeys.SPENDING_RECURRING, "planned", startDate, endDate],
    queryFn: () => getPlannedPayments(startDate, endDate),
    enabled: startDate <= endDate,
  });
  return query.data ?? NO_PLAN;
}

/** Recording a payment adds an entry, so balances and reports change too. */
function refreshAfterRecording(qc: QueryClient) {
  invalidateSpendingCaches(qc);
  qc.invalidateQueries({ queryKey: [QueryKeys.SPENDING_SETTINGS] });
  qc.invalidateQueries({ queryKey: [QueryKeys.SPENDING_RECURRING] });
  qc.invalidateQueries({ queryKey: [QueryKeys.ACTIVITIES] });
  qc.invalidateQueries({ queryKey: [QueryKeys.ACTIVITY_DATA] });
}

export function useRecurringPaymentMutations() {
  const qc = useQueryClient();
  const saveFailed = () => toast.error(i18n.t("spending:recurring.saveFailed"));

  const save = useMutation({
    mutationFn: async ({ id, input }: { id?: string; input: RecurringPaymentInput }) => {
      await trackAccount(input.accountId);
      if (id) await updateRecurringPayment(id, input);
      else await createRecurringPayment(input);
      // One that is already due appears in the entries at once.
      await recordDueRecurringPayments();
    },
    onSettled: () => refreshAfterRecording(qc),
    onError: saveFailed,
  });
  const remove = useMutation({
    mutationFn: (id: string) => deleteRecurringPayment(id),
    onSettled: () => qc.invalidateQueries({ queryKey: [QueryKeys.SPENDING_RECURRING] }),
    onError: saveFailed,
  });
  const confirm = useMutation({
    mutationFn: (due: { id: string; dueDate: string; amount: number }) =>
      confirmRecurringPayment(due.id, due.dueDate, due.amount),
    onSettled: () => refreshAfterRecording(qc),
    onError: saveFailed,
  });
  const skip = useMutation({
    mutationFn: (due: { id: string; dueDate: string }) => skipRecurringPayment(due.id, due.dueDate),
    onSettled: () => refreshAfterRecording(qc),
    onError: saveFailed,
  });
  return { save, remove, confirm, skip };
}

/** Records the payments that are due when the app opens, and again each new day. */
export function useRecordDuePayments() {
  const qc = useQueryClient();
  const today = useTodayISO();
  const { isEnabled } = useSpendingSettings();
  const { mutate } = useMutation({
    mutationFn: recordDueRecurringPayments,
    onSuccess: ({ recorded }) => {
      if (recorded === 0) return;
      refreshAfterRecording(qc);
      toast.success(i18n.t("spending:recurring.recorded", { total: recorded }));
    },
  });
  useEffect(() => {
    if (isEnabled) mutate();
  }, [isEnabled, today, mutate]);
}
