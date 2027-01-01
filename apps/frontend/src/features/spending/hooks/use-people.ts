import i18n from "i18next";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { toast } from "sonner";

import { QueryKeys } from "@/lib/query-keys";

import { createPerson, listPeople, removePerson, updatePerson } from "../adapters/people";
import { invalidateSpendingCaches } from "../lib/invalidation";
import { nextPersonColor } from "../lib/people";
import type { Person, UpdatePerson } from "../types/person";

const NO_PEOPLE: Person[] = [];

/** Everyone, archived people included: past entries still show them. */
export function usePeople() {
  const query = useQuery<Person[], Error>({
    queryKey: [QueryKeys.SPENDING_PEOPLE],
    queryFn: listPeople,
    staleTime: 60_000,
  });
  return {
    people: query.data ?? NO_PEOPLE,
    isLoading: query.isLoading,
    isError: query.isError,
    refetch: query.refetch,
  };
}

export function usePeopleMutations() {
  const qc = useQueryClient();
  const invalidate = () => {
    invalidateSpendingCaches(qc);
    return qc.invalidateQueries({ queryKey: [QueryKeys.SPENDING_PEOPLE] });
  };

  const create = useMutation({
    mutationFn: (name: string) =>
      createPerson({
        name,
        color: nextPersonColor(qc.getQueryData<Person[]>([QueryKeys.SPENDING_PEOPLE]) ?? []),
      }),
    onSuccess: invalidate,
    onError: () => toast.error(i18n.t("spending:people.addFailed")),
  });
  const update = useMutation({
    mutationFn: ({ id, patch }: { id: string; patch: UpdatePerson }) => updatePerson(id, patch),
    onSuccess: invalidate,
    onError: () => toast.error(i18n.t("spending:people.saveFailed")),
  });
  const remove = useMutation({
    mutationFn: (id: string) => removePerson(id),
    onSuccess: invalidate,
    onError: () => toast.error(i18n.t("spending:people.removeFailed")),
  });
  return { create, update, remove };
}
