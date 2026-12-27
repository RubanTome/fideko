import { useState } from "react";
import { useTranslation } from "react-i18next";

import {
  Command,
  CommandEmpty,
  CommandGroup,
  CommandInput,
  CommandItem,
  CommandList,
  Icons,
  Popover,
  PopoverContent,
  PopoverTrigger,
  Sheet,
  SheetContent,
  SheetHeader,
  SheetScreen,
  SheetScreenTrigger,
  SheetTitle,
  SheetTrigger,
  useInSheetNavigation,
} from "@wealthfolio/ui";

import { useIsMobileViewport } from "@/hooks/use-platform";
import { cn } from "@/lib/utils";

import { usePeople, usePeopleMutations } from "../hooks/use-people";
import { findPersonByName } from "../lib/people";
import { PersonDot } from "./person-dot";

interface PeoplePickerProps {
  trigger: React.ReactElement;
  selectedIds: readonly string[];
  /** Takes an updater, so a person added while the list changes is not lost. */
  onChange: (update: (selected: string[]) => string[]) => void;
}

/** Ticks the people an entry is for, and adds a missing one on the spot. */
export function PeoplePicker({ trigger, selectedIds, onChange }: PeoplePickerProps) {
  const { t } = useTranslation();
  const isMobile = useIsMobileViewport();
  const inSheetNavigation = useInSheetNavigation();
  const fillsSheet = isMobile || inSheetNavigation;
  const [open, setOpen] = useState(false);
  const [search, setSearch] = useState("");
  const { people, isError, refetch } = usePeople();
  const { create } = usePeopleMutations();

  // Someone archived stays listed on the entries that already have them.
  const offered = people.filter((person) => !person.isArchived || selectedIds.includes(person.id));
  const newName = search.trim();
  const canCreate = newName !== "" && !isError && !findPersonByName(offered, newName);

  const toggle = (id: string) =>
    onChange((selected) =>
      selected.includes(id) ? selected.filter((other) => other !== id) : [...selected, id],
    );
  const handleCreate = () => {
    if (create.isPending) return;
    create.mutate(newName, {
      onSuccess: (person) => {
        onChange((selected) => [...selected.filter((id) => id !== person.id), person.id]);
        setSearch("");
      },
    });
  };

  const commandContent = (
    <Command
      className={cn(
        fillsSheet &&
          "h-auto min-h-0 flex-auto rounded-none bg-transparent [&_[data-slot=command-input-wrapper]]:shrink-0",
      )}
    >
      {isError && (
        <div className="text-2xs border-warning-subtle-border bg-warning-subtle text-warning-subtle-foreground flex items-center justify-between gap-2 border-b px-3 py-1.5">
          <span>{t("spending:people.loadError")}</span>
          <button
            type="button"
            onClick={() => void refetch()}
            className="text-foreground hover:underline"
          >
            {t("common:retry")}
          </button>
        </div>
      )}
      <CommandInput
        placeholder={t("spending:people.search")}
        value={search}
        onValueChange={setSearch}
      />
      <CommandList className={cn(fillsSheet && "max-h-none min-h-0 flex-auto")}>
        {!canCreate && (
          <CommandEmpty>
            <div className="text-muted-foreground p-3 text-center text-xs">
              {t("spending:people.empty")}
            </div>
          </CommandEmpty>
        )}
        <CommandGroup>
          {offered.map((person) => (
            <CommandItem
              key={person.id}
              value={person.name}
              onSelect={() => toggle(person.id)}
              className="flex items-center gap-2"
            >
              <PersonDot person={person} />
              <span className="min-w-0 flex-1 truncate">{person.name}</span>
              {selectedIds.includes(person.id) && (
                <Icons.Check
                  data-slot="command-item-check"
                  className="text-muted-foreground h-3.5 w-3.5"
                />
              )}
            </CommandItem>
          ))}
          {canCreate && (
            <CommandItem
              // Holds the search text, so the filter always keeps it.
              value={`+ ${newName}`}
              onSelect={handleCreate}
              disabled={create.isPending}
              className="text-primary flex items-center gap-2"
            >
              <Icons.Plus className="h-3.5 w-3.5" />
              {t("spending:people.addNamed", { name: newName })}
            </CommandItem>
          )}
        </CommandGroup>
      </CommandList>
    </Command>
  );

  const title = t("spending:people.label");

  // Opens like the event picker: a screen of a phone form's sheet, a bottom
  // sheet elsewhere on phones, and a popover on larger screens.
  if (inSheetNavigation) {
    return (
      <>
        <SheetScreenTrigger render={trigger} open={open} onOpenChange={setOpen} />
        <SheetScreen open={open} onOpenChange={setOpen} title={title}>
          {commandContent}
        </SheetScreen>
      </>
    );
  }

  if (isMobile) {
    return (
      <Sheet open={open} onOpenChange={setOpen}>
        <SheetTrigger render={trigger} />
        <SheetContent
          side="bottom"
          className="mx-1 flex flex-col gap-0 overflow-hidden rounded-t-4xl p-0 [--overlay-max-height:85dvh]"
        >
          <SheetHeader className="shrink-0 border-b px-4 py-4 pe-16 text-start">
            <SheetTitle>{title}</SheetTitle>
          </SheetHeader>
          {commandContent}
        </SheetContent>
      </Sheet>
    );
  }

  return (
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverTrigger render={trigger} />
      <PopoverContent className="w-70 p-0" align="start">
        {commandContent}
      </PopoverContent>
    </Popover>
  );
}
