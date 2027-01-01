import { useTranslation } from "react-i18next";

import { usePeople } from "@/features/spending/hooks/use-people";

import { OverviewCard } from "./overview-card";

export function PeopleOverviewCard() {
  const { t } = useTranslation();
  const { people, isLoading, isError } = usePeople();

  return (
    <OverviewCard
      title={t("settings:spending.people.title")}
      description={t("settings:spending.people.text")}
      chips={people
        .filter((person) => !person.isArchived)
        .map((person) => ({ id: person.id, name: person.name, color: person.color ?? null }))}
      manageHref="/settings/spending/people"
      emptyTitle={t("settings:spending.people.empty_title")}
      emptyDescription={t("settings:spending.people.empty_description")}
      emptyCtaLabel={t("settings:spending.people.add")}
      isLoading={isLoading}
      isError={isError}
      errorTitle={t("spending:people.loadError")}
      errorDescription={t("settings:spending.people.error_description")}
      chipShape="tag"
      maxVisible={20}
    />
  );
}
