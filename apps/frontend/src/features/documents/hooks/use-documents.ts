import i18n from "i18next";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { toast } from "sonner";

import { QueryKeys } from "@/lib/query-keys";
import { formatDateISO } from "@/lib/utils";

import {
  createDocument,
  deleteDocument,
  getDocumentContent,
  listDocuments,
  updateDocument,
} from "../adapters/documents";
import { reducePhoto, toBase64 } from "../lib/document-file";
import type { DocumentInput, DocumentKind, FinanceDocument } from "../types";

const NO_DOCUMENTS: FinanceDocument[] = [];
const LIST_KEY = [QueryKeys.DOCUMENTS, "list"];

export function useDocuments() {
  const query = useQuery<FinanceDocument[], Error>({
    queryKey: LIST_KEY,
    queryFn: listDocuments,
    // Each row shows the entry it belongs to, which changes elsewhere in the app.
    staleTime: 0,
  });
  return {
    documents: query.data ?? NO_DOCUMENTS,
    isLoading: query.isLoading,
    isError: query.isError,
  };
}

/** The file of a document, in base64. It never changes once stored. */
export function useDocumentContent(id: string) {
  return useQuery({
    queryKey: [QueryKeys.DOCUMENTS, "content", id],
    queryFn: () => getDocumentContent(id),
    staleTime: Infinity,
  });
}

export function useDocumentMutations() {
  const qc = useQueryClient();
  const refreshList = () => qc.invalidateQueries({ queryKey: LIST_KEY });

  const add = useMutation({
    mutationFn: async ({ file, kind }: { file: File; kind: DocumentKind }) => {
      const isPhoto = file.type.startsWith("image/");
      const content = await toBase64(await reducePhoto(file));
      return createDocument(
        {
          kind,
          // A camera names its photos with numbers, which say nothing.
          name: isPhoto
            ? i18n.t("documents:photoName")
            : file.name.replace(/\.[^.]+$/, "").slice(0, 200) || i18n.t("documents:photoName"),
          documentDate: formatDateISO(new Date()),
        },
        content,
      );
    },
    onSuccess: (added) => {
      qc.setQueryData<FinanceDocument[]>(LIST_KEY, (list) => list && [added, ...list]);
      void refreshList();
    },
    onError: () => toast.error(i18n.t("documents:addFailed")),
  });
  const update = useMutation({
    mutationFn: ({ id, details }: { id: string; details: DocumentInput }) =>
      updateDocument(id, details),
    onSettled: refreshList,
    onError: () => toast.error(i18n.t("documents:saveFailed")),
  });
  const remove = useMutation({
    mutationFn: deleteDocument,
    onSettled: refreshList,
    onError: () => toast.error(i18n.t("documents:saveFailed")),
  });
  return { add, update, remove };
}
