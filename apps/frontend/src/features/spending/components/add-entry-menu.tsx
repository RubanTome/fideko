import { ActionPalette } from "@/components/action-palette";
import { Button, Icons } from "@wealthfolio/ui";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { useLocation, useNavigate } from "react-router-dom";
import { SPENDING_ENTRY_PATH, spendingEntryNavigationOptions } from "../lib/activity-entry";

/** The "Add" button of the spending page: an expense, an income or a transfer. */
export function AddEntryMenu() {
  const { t } = useTranslation();
  const navigate = useNavigate();
  const location = useLocation();
  const [open, setOpen] = useState(false);
  const openForm = (type: string) =>
    navigate(`${SPENDING_ENTRY_PATH}?type=${type}`, spendingEntryNavigationOptions(location));

  return (
    <ActionPalette
      open={open}
      onOpenChange={setOpen}
      groups={[
        {
          items: [
            {
              icon: Icons.ArrowUpRight,
              label: t("spending:cashForm.addExpense"),
              onClick: () => openForm("WITHDRAWAL"),
            },
            {
              icon: Icons.ArrowDownLeft,
              label: t("spending:cashForm.addIncome"),
              onClick: () => openForm("DEPOSIT"),
            },
            {
              icon: Icons.ArrowLeftRight,
              label: t("spending:cashForm.transfer"),
              onClick: () => openForm("TRANSFER"),
            },
          ],
        },
      ]}
      trigger={
        <Button size="sm">
          <Icons.Plus className="me-2 h-3.5 w-3.5" />
          {t("common:add")}
        </Button>
      }
    />
  );
}
