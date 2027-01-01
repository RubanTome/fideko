import { useState } from "react";
import { useTranslation } from "react-i18next";

import {
  AlertDialog,
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
  Button,
  Card,
  Empty,
  EmptyContent,
  EmptyDescription,
  EmptyHeader,
  EmptyMedia,
  EmptyTitle,
  Icons,
  MoneyInput,
  Page,
  PageContent,
  PageHeader,
  PrivacyAmount,
  Skeleton,
  useDateFormatting,
} from "@wealthfolio/ui";

import { useAccounts } from "@/hooks/use-accounts";
import { useTaxonomy } from "@/hooks/use-taxonomies";
import { useSettingsContext } from "@/lib/settings-provider";
import { getCategoryLabel } from "@/lib/taxonomy-labels";
import { useBackNavigation } from "@/pages/layouts/mobile-stack/use-mobile-stack";

import { CategoryIconTile } from "../components/category-chips";
import { RecurringPaymentSheet } from "../components/recurring-payment-sheet";
import { SpendingSetupPrompt } from "../components/spending-setup-prompt";
import { usePeople } from "../hooks/use-people";
import {
  usePlannedPayments,
  useRecurringPaymentMutations,
  useRecurringPayments,
  useTodayISO,
} from "../hooks/use-recurring-payments";
import { useSpendingSettings } from "../hooks/use-spending-settings";
import { peopleOf } from "../lib/people";
import { addMonthsISO, intervalLabel, needsConfirmation } from "../lib/recurring";
import type { RecurringPayment } from "../types/recurring";

/** Subscriptions, bills and salaries: declared once, recorded on their dates. */
export default function RecurringPaymentsPage() {
  const { t } = useTranslation();
  const goBack = useBackNavigation();
  const today = useTodayISO();
  const { settings } = useSettingsContext();
  const currency = settings?.baseCurrency ?? "USD";
  const { isEnabled, isLoading: settingsLoading } = useSpendingSettings();
  const { payments, isLoading, isError } = useRecurringPayments();
  const planned = usePlannedPayments(today, addMonthsISO(today, 12));
  const { remove } = useRecurringPaymentMutations();
  const [editing, setEditing] = useState<RecurringPayment | "new" | null>(null);
  const [removing, setRemoving] = useState<RecurringPayment | null>(null);

  const toConfirm = payments.filter((payment) => needsConfirmation(payment, today));
  // Today is left out, so that a monthly payment counts twelve times and not thirteen.
  const yearly = (isIncome: boolean) =>
    planned
      .filter((payment) => payment.isIncome === isIncome && payment.date > today)
      .reduce((total, payment) => total + payment.amount, 0);
  const groups = [
    {
      title: t("spending:cashFlow.spending"),
      rows: payments.filter((p) => !p.isIncome),
    },
    { title: t("common:income"), rows: payments.filter((p) => p.isIncome) },
  ].filter((group) => group.rows.length > 0);

  const addButton = (
    <Button size="sm" onClick={() => setEditing("new")}>
      <Icons.Plus className="me-2 h-3.5 w-3.5" />
      {t("common:add")}
    </Button>
  );

  return (
    <Page>
      <PageHeader
        heading={t("spending:recurring.title")}
        text={t("spending:recurring.subtitle")}
        onBack={goBack}
        actions={isEnabled && payments.length > 0 && addButton}
      />
      <PageContent className="space-y-6">
        {settingsLoading || isLoading ? (
          <Skeleton className="h-48" />
        ) : !isEnabled ? (
          <SpendingSetupPrompt />
        ) : isError ? (
          <p className="text-muted-foreground py-8 text-center text-sm">
            {t("spending:recurring.loadFailed")}
          </p>
        ) : payments.length === 0 ? (
          <Empty>
            <EmptyHeader>
              <EmptyMedia variant="icon">
                <Icons.Calendar />
              </EmptyMedia>
              <EmptyTitle>{t("spending:recurring.emptyTitle")}</EmptyTitle>
              <EmptyDescription>{t("spending:recurring.emptyDescription")}</EmptyDescription>
            </EmptyHeader>
            <EmptyContent>{addButton}</EmptyContent>
          </Empty>
        ) : (
          <>
            {toConfirm.length > 0 && (
              <section className="space-y-2">
                <h2 className="text-sm font-medium">{t("spending:recurring.toConfirm")}</h2>
                <Card className="divide-border divide-y p-0">
                  {toConfirm.map((payment) => (
                    // Keyed by date: the next one starts again from the usual amount.
                    <ConfirmRow key={`${payment.id}:${payment.nextDueDate}`} payment={payment} />
                  ))}
                </Card>
              </section>
            )}
            <div className="grid gap-3 sm:grid-cols-2">
              <YearlyCard
                label={t("spending:recurring.fixedCosts")}
                yearly={yearly(false)}
                currency={currency}
              />
              <YearlyCard
                label={t("spending:recurring.fixedIncome")}
                yearly={yearly(true)}
                currency={currency}
              />
            </div>
            {groups.map((group) => (
              <section key={group.title} className="space-y-2">
                <h2 className="text-sm font-medium">{group.title}</h2>
                <Card className="divide-border divide-y p-0">
                  {group.rows.map((payment) => (
                    <PaymentRow
                      key={payment.id}
                      payment={payment}
                      onEdit={() => setEditing(payment)}
                      onRemove={() => setRemoving(payment)}
                    />
                  ))}
                </Card>
              </section>
            ))}
          </>
        )}
      </PageContent>

      {editing && (
        <RecurringPaymentSheet
          payment={editing === "new" ? null : editing}
          onClose={() => setEditing(null)}
        />
      )}
      <AlertDialog open={removing !== null} onOpenChange={(open) => !open && setRemoving(null)}>
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>
              {t("spending:recurring.removeTitle", { name: removing?.name })}
            </AlertDialogTitle>
            <AlertDialogDescription>
              {t("spending:recurring.removeDescription")}
            </AlertDialogDescription>
          </AlertDialogHeader>
          <AlertDialogFooter>
            <AlertDialogCancel>{t("common:cancel")}</AlertDialogCancel>
            <AlertDialogAction
              variant="destructive"
              onClick={() => {
                if (removing) remove.mutate(removing.id);
                setRemoving(null);
              }}
            >
              {t("common:remove")}
            </AlertDialogAction>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
    </Page>
  );
}

function YearlyCard({
  label,
  yearly,
  currency,
}: {
  label: string;
  yearly: number;
  currency: string;
}) {
  const { t } = useTranslation();
  return (
    <Card className="p-4">
      <p className="text-muted-foreground text-sm">{label}</p>
      <p className="text-xl font-semibold tabular-nums">
        <PrivacyAmount value={yearly / 12} currency={currency} />
        <span className="text-muted-foreground text-sm font-normal">
          {" "}
          {t("spending:recurring.perMonth")}
        </span>
      </p>
      <p className="text-muted-foreground text-xs tabular-nums">
        <PrivacyAmount value={yearly} currency={currency} />{" "}
        {t("spending:recurring.nextTwelveMonths")}
      </p>
    </Card>
  );
}

function usePaymentAccount(payment: RecurringPayment) {
  const { accounts } = useAccounts();
  return accounts?.find((account) => account.id === payment.accountId);
}

function useDayLabel() {
  const formatting = useDateFormatting();
  return (dateISO: string) => {
    const [year, month, day] = dateISO.split("-").map(Number);
    return formatting.formatCalendarDate(
      { year, month, day },
      { day: "numeric", month: "short", year: "numeric" },
    );
  };
}

function PaymentRow({
  payment,
  onEdit,
  onRemove,
}: {
  payment: RecurringPayment;
  onEdit: () => void;
  onRemove: () => void;
}) {
  const { t } = useTranslation();
  const dayLabel = useDayLabel();
  const account = usePaymentAccount(payment);
  const { people } = usePeople();
  const { data: taxonomy } = useTaxonomy(payment.taxonomyId ?? null);
  const category = taxonomy?.categories.find((item) => item.id === payment.categoryId);
  const details = [
    intervalLabel(t, payment.intervalMonths),
    payment.nextDueDate
      ? t("spending:recurring.nextOn", { date: dayLabel(payment.nextDueDate) })
      : t("spending:recurring.ended"),
    account?.name,
    category && getCategoryLabel(t, category.taxonomyId, category.id, category.name),
    peopleOf(people, payment.personIds)
      .map((person) => person.name)
      .join(", "),
  ].filter(Boolean);

  return (
    <div className="flex items-center gap-3 px-4 py-3">
      <CategoryIconTile icon={category?.icon ?? null} color={category?.color ?? null} />
      <div className="min-w-0 flex-1">
        <p className="truncate text-sm font-medium">{payment.name}</p>
        <p className="text-muted-foreground text-xs">{details.join(" · ")}</p>
      </div>
      <span className="shrink-0 text-sm font-medium tabular-nums">
        <PrivacyAmount value={Number(payment.amount)} currency={account?.currency ?? "USD"} />
      </span>
      <div className="flex shrink-0 items-center">
        <Button
          variant="ghost"
          size="sm"
          onClick={onEdit}
          aria-label={t("spending:recurring.editNamed", { name: payment.name })}
        >
          <Icons.Pencil className="h-4 w-4" />
        </Button>
        <Button
          variant="ghost"
          size="sm"
          onClick={onRemove}
          aria-label={t("common:remove_item", { name: payment.name })}
        >
          <Icons.Trash className="h-4 w-4" />
        </Button>
      </div>
    </div>
  );
}

/** A due payment whose amount varies: the user corrects it, then adds or skips it. */
function ConfirmRow({ payment }: { payment: RecurringPayment }) {
  const { t } = useTranslation();
  const dayLabel = useDayLabel();
  const account = usePaymentAccount(payment);
  const { confirm, skip } = useRecurringPaymentMutations();
  const [amount, setAmount] = useState<number | undefined>(Number(payment.amount));
  const dueDate = payment.nextDueDate ?? "";
  const isPending = confirm.isPending || skip.isPending;

  return (
    <form
      className="flex flex-wrap items-center gap-3 px-4 py-3"
      onSubmit={(event) => {
        event.preventDefault();
        if (amount && !isPending) confirm.mutate({ id: payment.id, dueDate, amount });
      }}
    >
      <div className="min-w-0 flex-1">
        <p className="truncate text-sm font-medium">{payment.name}</p>
        <p className="text-muted-foreground text-xs">{dayLabel(dueDate)}</p>
      </div>
      <div className="flex items-center gap-2">
        <MoneyInput
          aria-label={t("spending:recurring.amountOf", { name: payment.name })}
          className="w-28"
          value={amount}
          onValueChange={setAmount}
        />
        <span className="text-muted-foreground text-xs">{account?.currency}</span>
        <Button type="submit" size="sm" disabled={!amount || isPending}>
          {t("common:confirm")}
        </Button>
        <Button
          type="button"
          size="sm"
          variant="ghost"
          disabled={isPending}
          onClick={() => skip.mutate({ id: payment.id, dueDate })}
        >
          {t("spending:recurring.skip")}
        </Button>
      </div>
    </form>
  );
}
