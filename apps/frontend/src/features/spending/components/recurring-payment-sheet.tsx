import { useState } from "react";
import { useTranslation } from "react-i18next";

import {
  Button,
  DatePickerInput,
  Icons,
  Input,
  Label,
  MoneyInput,
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
  Sheet,
  SheetContent,
  SheetFooter,
  SheetHeader,
  SheetTitle,
  Spinner,
  Switch,
} from "@wealthfolio/ui";

import { useAccounts } from "@/hooks/use-accounts";
import { useIsMobileViewport } from "@/hooks/use-platform";
import { useTaxonomy } from "@/hooks/use-taxonomies";
import { getCategoryLabel } from "@/lib/taxonomy-labels";
import { cn, formatDateISO, parseLocalDate } from "@/lib/utils";

import { usePeople } from "../hooks/use-people";
import { useRecurringPaymentMutations, useTodayISO } from "../hooks/use-recurring-payments";
import { useSpendingSettings } from "../hooks/use-spending-settings";
import { isCreditCardAccountType, isSpendingAccountType } from "../lib/constants";
import { peopleOf } from "../lib/people";
import type { RecurringPayment } from "../types/recurring";
import { IntervalSelect } from "./interval-select";
import { PeoplePicker } from "./people-picker";
import { QuickCategorizePopover } from "./quick-categorize-popover";
import { SegmentedToggle } from "./segmented-toggle";

interface RecurringPaymentSheetProps {
  /** The payment to edit, or null to add one. */
  payment: RecurringPayment | null;
  onClose: () => void;
}

/** Declares a subscription, a bill or a salary, or edits one. */
export function RecurringPaymentSheet({ payment, onClose }: RecurringPaymentSheetProps) {
  const { t } = useTranslation();
  const isMobile = useIsMobileViewport();
  const today = useTodayISO();
  const { accounts } = useAccounts();
  const { settings } = useSpendingSettings();
  const { people } = usePeople();
  const { save } = useRecurringPaymentMutations();

  const [isIncome, setIsIncome] = useState(payment?.isIncome ?? false);
  const [name, setName] = useState(payment?.name ?? "");
  const [amount, setAmount] = useState<number | undefined>(
    payment ? Number(payment.amount) : undefined,
  );
  const [pickedAccountId, setPickedAccountId] = useState(payment?.accountId ?? "");
  const [nextDueDate, setNextDueDate] = useState(payment?.nextDueDate ?? today);
  const [intervalMonths, setIntervalMonths] = useState(payment?.intervalMonths ?? 1);
  const [endDate, setEndDate] = useState(payment?.endDate ?? null);
  const [category, setCategory] = useState(
    payment?.taxonomyId && payment.categoryId
      ? { taxonomyId: payment.taxonomyId, categoryId: payment.categoryId }
      : null,
  );
  const [personIds, setPersonIds] = useState(payment?.personIds ?? []);
  const [autoRecord, setAutoRecord] = useState(payment?.autoRecord ?? true);

  const offeredAccounts = (accounts ?? []).filter(
    (account) =>
      isSpendingAccountType(account.accountType) &&
      (account.isActive || account.id === payment?.accountId) &&
      (!isIncome || !isCreditCardAccountType(account.accountType)),
  );
  const trackedAccounts = offeredAccounts.filter((item) => settings?.accountIds.includes(item.id));
  const defaultAccounts = trackedAccounts.length > 0 ? trackedAccounts : offeredAccounts;
  const account =
    offeredAccounts.find((candidate) => candidate.id === pickedAccountId) ??
    (defaultAccounts.length === 1 ? defaultAccounts[0] : undefined);

  const { data: taxonomy } = useTaxonomy(category?.taxonomyId ?? null);
  const categoryRecord = taxonomy?.categories.find((item) => item.id === category?.categoryId);
  const categoryName = categoryRecord
    ? getCategoryLabel(t, categoryRecord.taxonomyId, categoryRecord.id, categoryRecord.name)
    : "";
  const peopleNames = peopleOf(people, personIds)
    .map((person) => person.name)
    .join(", ");

  const endsTooEarly = !!endDate && endDate < nextDueDate;
  const canSave = name.trim() !== "" && !!amount && !!account && !endsTooEarly && !save.isPending;

  const handleSubmit = (event: React.FormEvent) => {
    event.preventDefault();
    // The pickers render in a portal, yet their submits still bubble up to this form.
    if (event.target !== event.currentTarget || !canSave || !account || !amount) return;
    save.mutate(
      {
        id: payment?.id,
        input: {
          name: name.trim(),
          accountId: account.id,
          isIncome,
          amount,
          taxonomyId: category?.taxonomyId ?? null,
          categoryId: category?.categoryId ?? null,
          personIds,
          intervalMonths,
          nextDueDate,
          endDate,
          autoRecord,
        },
      },
      { onSuccess: onClose },
    );
  };

  const pickerChevron = (
    <Icons.ChevronDown className="ms-2 h-4 w-4 shrink-0 opacity-50" aria-hidden="true" />
  );

  return (
    <Sheet open onOpenChange={(open) => !open && onClose()}>
      <SheetContent
        side={isMobile ? "bottom" : "center"}
        className={cn(
          "flex flex-col overflow-hidden sm:max-w-md",
          isMobile && "rounded-t-4xl mx-1 [--overlay-max-height:90dvh]",
        )}
      >
        <SheetHeader className="shrink-0">
          <SheetTitle>
            {payment ? t("spending:recurring.edit") : t("spending:recurring.add")}
          </SheetTitle>
        </SheetHeader>
        <form onSubmit={handleSubmit} className="mt-4 flex min-h-0 flex-1 flex-col">
          <div className="min-h-0 flex-1 space-y-4 overflow-y-auto px-1 pb-1">
            <SegmentedToggle
              ariaLabel={t("common:type")}
              items={[
                { value: "expense", label: t("spending:recurring.expense") },
                { value: "income", label: t("common:income") },
              ]}
              value={isIncome ? "income" : "expense"}
              onChange={(value) => {
                setIsIncome(value === "income");
                // Expense and income categories are separate lists.
                setCategory(null);
              }}
            />
            <div className="space-y-2">
              <Label htmlFor="recurring-name">{t("common:name")}</Label>
              <Input
                id="recurring-name"
                autoComplete="off"
                placeholder={t("spending:recurring.namePlaceholder")}
                value={name}
                onChange={(event) => setName(event.target.value)}
              />
            </div>
            <div className="grid grid-cols-2 gap-3">
              <div className="space-y-2">
                <Label htmlFor="recurring-amount">
                  {t("common:amount")}
                  {account && ` (${account.currency})`}
                </Label>
                <MoneyInput id="recurring-amount" value={amount} onValueChange={setAmount} />
              </div>
              <div className="space-y-2">
                <Label>{t("spending:recurring.frequency")}</Label>
                <IntervalSelect value={intervalMonths} onChange={setIntervalMonths} />
              </div>
            </div>
            <div className="space-y-2">
              <Label>{t("common:account")}</Label>
              <Select
                items={offeredAccounts.map((item) => ({
                  value: item.id,
                  label: `${item.name} (${item.currency})`,
                }))}
                value={account?.id ?? ""}
                onValueChange={(value) => setPickedAccountId(value ?? "")}
              >
                <SelectTrigger aria-label={t("common:account")}>
                  <SelectValue placeholder={t("spending:cashForm.selectAccount")} />
                </SelectTrigger>
                <SelectContent>
                  {offeredAccounts.map((item) => (
                    <SelectItem key={item.id} value={item.id}>
                      {item.name} ({item.currency})
                    </SelectItem>
                  ))}
                </SelectContent>
              </Select>
            </div>
            <div className="grid grid-cols-2 gap-3">
              <div className="space-y-2">
                <Label>{t("spending:recurring.nextPayment")}</Label>
                <DatePickerInput
                  aria-label={t("spending:recurring.nextPayment")}
                  value={parseLocalDate(nextDueDate)}
                  onChange={(date) => date && setNextDueDate(formatDateISO(date))}
                />
              </div>
              <div className="space-y-2">
                <Label>{t("spending:recurring.endDate")}</Label>
                <DatePickerInput
                  aria-label={t("spending:recurring.endDate")}
                  value={endDate ? parseLocalDate(endDate) : undefined}
                  onChange={(date) => setEndDate(date ? formatDateISO(date) : null)}
                />
              </div>
            </div>
            {endsTooEarly && (
              <p className="text-destructive text-sm">{t("spending:recurring.endsTooEarly")}</p>
            )}
            <div className="space-y-2">
              <Label>{t("spending:filters.category")}</Label>
              <QuickCategorizePopover
                title={t("spending:filters.category")}
                scope={isIncome ? "income" : "expense"}
                selectedCategoryId={category?.categoryId ?? null}
                onSelect={(taxonomyId, categoryId) => setCategory({ taxonomyId, categoryId })}
                onClear={() => setCategory(null)}
                trigger={
                  <Button
                    type="button"
                    variant="field"
                    className="w-full justify-between"
                    aria-label={
                      categoryName
                        ? t("spending:transactions.changeCategory", {
                            name: categoryName,
                          })
                        : t("spending:cashForm.pickCategory")
                    }
                  >
                    <span className={cn("truncate", !categoryName && "text-muted-foreground")}>
                      {categoryName || t("spending:cashForm.pickCategory")}
                    </span>
                    {pickerChevron}
                  </Button>
                }
              />
            </div>
            <div className="space-y-2">
              <Label>{t("spending:people.label")}</Label>
              <PeoplePicker
                selectedIds={personIds}
                onChange={setPersonIds}
                trigger={
                  <Button
                    type="button"
                    variant="field"
                    className="w-full justify-between"
                    aria-label={
                      peopleNames
                        ? t("spending:people.change", { names: peopleNames })
                        : t("spending:people.label")
                    }
                  >
                    <span className={cn("truncate", !peopleNames && "text-muted-foreground")}>
                      {peopleNames || t("spending:people.optional")}
                    </span>
                    {pickerChevron}
                  </Button>
                }
              />
            </div>
            <div className="flex items-center justify-between gap-4">
              <div>
                <Label htmlFor="recurring-auto">{t("spending:recurring.auto")}</Label>
                <p className="text-muted-foreground text-xs">
                  {autoRecord ? t("spending:recurring.autoOn") : t("spending:recurring.autoOff")}
                </p>
              </div>
              <Switch id="recurring-auto" checked={autoRecord} onCheckedChange={setAutoRecord} />
            </div>
          </div>
          <SheetFooter className="shrink-0 gap-2 pt-4">
            <Button type="button" variant="outline" onClick={onClose}>
              {t("common:cancel")}
            </Button>
            <Button type="submit" disabled={!canSave}>
              {save.isPending && <Spinner className="me-2 h-4 w-4" />}
              {payment ? t("common:save") : t("common:add")}
            </Button>
          </SheetFooter>
        </form>
      </SheetContent>
    </Sheet>
  );
}
