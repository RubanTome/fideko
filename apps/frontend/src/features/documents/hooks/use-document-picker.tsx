import { useRef } from "react";
import { useTranslation } from "react-i18next";

import { DOCUMENT_FILE_TYPES, PHOTO_FILE_TYPES } from "../lib/document-file";
import type { DocumentKind, FinanceDocument } from "../types";
import { useDocumentMutations } from "./use-documents";

interface DocumentPickerOptions {
  /** Opens a phone's camera at once; computers ask for a photo file. */
  camera?: boolean;
  /** The folder it goes to. By default, photos are receipts and PDF files invoices. */
  kind?: DocumentKind;
  onAdded: (document: FinanceDocument) => void;
}

/** Takes a photo or a PDF and stores it. Render `input`, and call `pick` from a click. */
export function useDocumentPicker({ camera = false, kind, onAdded }: DocumentPickerOptions) {
  const { t } = useTranslation();
  const inputRef = useRef<HTMLInputElement>(null);
  const { add } = useDocumentMutations();

  const input = (
    <input
      ref={inputRef}
      type="file"
      accept={camera ? PHOTO_FILE_TYPES : DOCUMENT_FILE_TYPES}
      capture={camera ? "environment" : undefined}
      className="hidden"
      aria-label={camera ? t("documents:scan") : t("documents:attach")}
      onChange={(event) => {
        const file = event.target.files?.[0];
        // So that the same file can be picked again after a failure.
        event.target.value = "";
        if (!file) return;
        const guess = file.type.startsWith("image/") ? "receipt" : "invoice";
        add.mutate({ file, kind: kind ?? guess }, { onSuccess: onAdded });
      }}
    />
  );
  return { input, pick: () => inputRef.current?.click(), isPending: add.isPending };
}
