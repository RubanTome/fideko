import { useState } from "react";
import { useTranslation } from "react-i18next";

import { Button, Icons, Spinner } from "@wealthfolio/ui";

import { useDocumentPicker } from "../hooks/use-document-picker";
import type { FinanceDocument } from "../types";
import { DocumentSheet } from "./document-sheet";

interface EntryDocumentsProps {
  documents: FinanceDocument[];
  onAttach: (id: string) => void;
  onDetach: (id: string) => void;
}

/** The receipts and invoices of an entry. Detaching one keeps it in the library. */
export function EntryDocuments({ documents, onAttach, onDetach }: EntryDocumentsProps) {
  const { t } = useTranslation();
  const [opened, setOpened] = useState<FinanceDocument | null>(null);
  const picker = useDocumentPicker({ onAdded: (added) => onAttach(added.id) });

  return (
    <div className="space-y-1">
      {documents.map((document) => (
        <div key={document.id} className="flex items-center gap-1">
          <Button
            type="button"
            variant="ghost"
            size="sm"
            className="min-w-0 flex-1 justify-start"
            onClick={() => setOpened(document)}
          >
            <Icons.FileText className="me-2 h-4 w-4 shrink-0" aria-hidden="true" />
            <span className="truncate">{document.name}</span>
          </Button>
          <Button
            type="button"
            variant="ghost"
            size="sm"
            aria-label={t("documents:detach", { name: document.name })}
            onClick={() => onDetach(document.id)}
          >
            <Icons.Close className="h-4 w-4" />
          </Button>
        </div>
      ))}
      {picker.input}
      <Button
        type="button"
        variant="outline"
        size="sm"
        disabled={picker.isPending}
        onClick={picker.pick}
      >
        {picker.isPending ? (
          <Spinner className="me-2 h-4 w-4" />
        ) : (
          <Icons.FileImage className="me-2 h-4 w-4" aria-hidden="true" />
        )}
        {t("documents:attach")}
      </Button>
      {opened && <DocumentSheet document={opened} onClose={() => setOpened(null)} />}
    </div>
  );
}
