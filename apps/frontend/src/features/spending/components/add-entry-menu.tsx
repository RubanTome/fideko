import { ActionPalette } from "@/components/action-palette";
import { useDocumentPicker } from "@/features/documents/hooks/use-document-picker";
import { Button, Icons, Spinner } from "@wealthfolio/ui";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { useLocation, useNavigate } from "react-router-dom";
import { SPENDING_ENTRY_PATH, spendingEntryNavigationOptions } from "../lib/activity-entry";

/** The "Add" button of the spending page; the last entry offers every type (refund, fee...). */
export function AddEntryMenu() {
  const { t } = useTranslation();
  const navigate = useNavigate();
  const location = useLocation();
  const [open, setOpen] = useState(false);
  const openForm = (query = "") =>
    navigate(`${SPENDING_ENTRY_PATH}${query}`, spendingEntryNavigationOptions(location));
  // The photo is stored first: it stays in the documents even if the form is closed.
  const scan = useDocumentPicker({
    camera: true,
    kind: "receipt",
    onAdded: (receipt) => openForm(`?type=WITHDRAWAL&document=${receipt.id}`),
  });

  return (
    <>
      {scan.input}
      <ActionPalette
        open={open}
        onOpenChange={setOpen}
        groups={[
          {
            items: [
              {
                icon: Icons.ArrowUpRight,
                label: t("spending:cashForm.addExpense"),
                onClick: () => openForm("?type=WITHDRAWAL"),
              },
              {
                icon: Icons.Receipt,
                label: t("documents:scan"),
                onClick: scan.pick,
              },
              {
                icon: Icons.ArrowDownLeft,
                label: t("spending:cashForm.addIncome"),
                onClick: () => openForm("?type=DEPOSIT"),
              },
              {
                icon: Icons.ArrowLeftRight,
                label: t("spending:cashForm.transfer"),
                onClick: () => openForm("?type=TRANSFER"),
              },
              {
                icon: Icons.Plus,
                label: t("spending:txTab.addTransaction"),
                onClick: () => openForm(),
              },
            ],
          },
        ]}
        trigger={
          <Button size="sm" disabled={scan.isPending}>
            {scan.isPending ? (
              <Spinner className="me-2 h-3.5 w-3.5" />
            ) : (
              <Icons.Plus className="me-2 h-3.5 w-3.5" />
            )}
            {t("common:add")}
          </Button>
        }
      />
    </>
  );
}
