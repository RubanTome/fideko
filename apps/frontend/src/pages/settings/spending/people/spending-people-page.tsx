import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Navigate } from "react-router-dom";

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
  Dialog,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Empty,
  EmptyContent,
  EmptyDescription,
  EmptyHeader,
  EmptyMedia,
  EmptyTitle,
  Icons,
  Input,
  Label,
  Skeleton,
} from "@wealthfolio/ui";

import { PersonDot } from "@/features/spending/components/person-dot";
import { usePeople, usePeopleMutations } from "@/features/spending/hooks/use-people";
import { useSpendingSettings } from "@/features/spending/hooks/use-spending-settings";
import { findPersonByName } from "@/features/spending/lib/people";
import type { Person } from "@/features/spending/types/person";

import { SettingsHeader } from "../../settings-header";
import { SpendingBackLink } from "../components/spending-back-link";

export default function SpendingPeoplePage() {
  const { t } = useTranslation();
  const { isEnabled, isLoading: settingsLoading } = useSpendingSettings();
  const { people, isLoading, isError } = usePeople();
  const { update, remove } = usePeopleMutations();
  /** The person being renamed, or "new" to add one. */
  const [editing, setEditing] = useState<Person | "new" | null>(null);
  const [removing, setRemoving] = useState<Person | null>(null);

  if (!settingsLoading && !isEnabled) {
    return <Navigate to="/settings/spending" replace />;
  }

  const sorted = [...people].sort((a, b) => Number(a.isArchived) - Number(b.isArchived));

  return (
    <div className="space-y-6">
      <SpendingBackLink />
      <SettingsHeader
        heading={t("settings:spending.people.title")}
        text={t("settings:spending.people.text")}
        backTo="/settings/spending"
        actionsInline
      >
        <Button
          size="sm"
          onClick={() => setEditing("new")}
          aria-label={t("settings:spending.people.add")}
        >
          <Icons.Plus className="h-3.5 w-3.5 sm:me-2" />
          <span className="hidden sm:inline">{t("settings:spending.people.add")}</span>
        </Button>
      </SettingsHeader>

      {isLoading ? (
        <Skeleton className="h-32" />
      ) : isError ? (
        <Empty>
          <EmptyHeader>
            <EmptyMedia variant="icon">
              <Icons.AlertTriangle />
            </EmptyMedia>
            <EmptyTitle>{t("spending:people.loadError")}</EmptyTitle>
          </EmptyHeader>
        </Empty>
      ) : sorted.length === 0 ? (
        <Empty>
          <EmptyHeader>
            <EmptyMedia variant="icon">
              <Icons.Users />
            </EmptyMedia>
            <EmptyTitle>{t("settings:spending.people.empty_title")}</EmptyTitle>
            <EmptyDescription>{t("settings:spending.people.empty_description")}</EmptyDescription>
          </EmptyHeader>
          <EmptyContent>
            <Button onClick={() => setEditing("new")}>
              <Icons.Plus className="me-2 h-4 w-4" />
              {t("settings:spending.people.add")}
            </Button>
          </EmptyContent>
        </Empty>
      ) : (
        <Card className="divide-border divide-y p-0">
          {sorted.map((person) => (
            <div key={person.id} className="flex items-center gap-3 px-4 py-3">
              <PersonDot person={person} />
              <span className="min-w-0 truncate text-sm font-medium">{person.name}</span>
              {person.isArchived && (
                <span className="text-muted-foreground shrink-0 text-xs">
                  {t("settings:spending.people.archived")}
                </span>
              )}
              <div className="ms-auto flex shrink-0 items-center gap-1">
                {person.isArchived ? (
                  <Button
                    variant="ghost"
                    size="sm"
                    disabled={update.isPending}
                    onClick={() => update.mutate({ id: person.id, patch: { isArchived: false } })}
                    aria-label={t("settings:spending.people.restore_named", { name: person.name })}
                  >
                    {t("settings:spending.people.restore")}
                  </Button>
                ) : (
                  <>
                    <Button
                      variant="ghost"
                      size="sm"
                      onClick={() => setEditing(person)}
                      aria-label={t("settings:spending.people.rename_named", { name: person.name })}
                    >
                      <Icons.Pencil className="h-4 w-4" />
                    </Button>
                    <Button
                      variant="ghost"
                      size="sm"
                      onClick={() => setRemoving(person)}
                      aria-label={t("common:remove_item", { name: person.name })}
                    >
                      <Icons.Trash className="h-4 w-4" />
                    </Button>
                  </>
                )}
              </div>
            </div>
          ))}
        </Card>
      )}

      {editing && (
        <PersonNameDialog
          person={editing === "new" ? null : editing}
          people={people}
          onClose={() => setEditing(null)}
        />
      )}

      <AlertDialog open={removing !== null} onOpenChange={(open) => !open && setRemoving(null)}>
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>
              {t("settings:spending.people.remove_title", { name: removing?.name })}
            </AlertDialogTitle>
            <AlertDialogDescription>
              {t("settings:spending.people.remove_description")}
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
    </div>
  );
}

function PersonNameDialog({
  person,
  people,
  onClose,
}: {
  person: Person | null;
  people: Person[];
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const { create, update } = usePeopleMutations();
  const [name, setName] = useState(person?.name ?? "");
  const trimmed = name.trim();
  const namesake = findPersonByName(people, trimmed);
  // Adding an archived name brings that person back, so only a rename may not take it.
  const isTaken = !!namesake && namesake.id !== person?.id && (!!person || !namesake.isArchived);
  const isPending = create.isPending || update.isPending;

  const handleSubmit = (event: React.FormEvent) => {
    event.preventDefault();
    if (!trimmed || isTaken || isPending) return;
    if (person) update.mutate({ id: person.id, patch: { name: trimmed } }, { onSuccess: onClose });
    else create.mutate(trimmed, { onSuccess: onClose });
  };

  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent className="sm:max-w-sm">
        <form onSubmit={handleSubmit} className="space-y-4">
          <DialogHeader>
            <DialogTitle>
              {person ? t("settings:spending.people.rename") : t("settings:spending.people.add")}
            </DialogTitle>
          </DialogHeader>
          <div className="space-y-2">
            <Label htmlFor="person-name">{t("common:name")}</Label>
            <Input
              id="person-name"
              autoFocus
              autoComplete="off"
              value={name}
              onChange={(event) => setName(event.target.value)}
              aria-invalid={isTaken}
              aria-describedby={isTaken ? "person-name-error" : undefined}
            />
            {isTaken && (
              <p id="person-name-error" className="text-destructive text-sm">
                {t("settings:spending.people.name_taken")}
              </p>
            )}
          </div>
          <DialogFooter>
            <Button type="button" variant="outline" onClick={onClose}>
              {t("common:cancel")}
            </Button>
            <Button type="submit" disabled={!trimmed || isTaken || isPending}>
              {person ? t("common:save") : t("common:add")}
            </Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  );
}
