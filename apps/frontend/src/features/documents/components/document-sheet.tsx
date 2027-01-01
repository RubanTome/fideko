import { useState } from "react";
import { useTranslation } from "react-i18next";
import { toast } from "sonner";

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
  DatePickerInput,
  Icons,
  Input,
  Label,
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
  Skeleton,
  Spinner,
  Textarea,
} from "@wealthfolio/ui";

import { openFileSaveDialog } from "@/adapters";
import { useIsMobileViewport } from "@/hooks/use-platform";
import { cn, formatDateISO, parseLocalDate } from "@/lib/utils";

import { useDocumentContent, useDocumentMutations } from "../hooks/use-documents";
import { downloadName, fromBase64 } from "../lib/document-file";
import { DOCUMENT_KINDS, type DocumentKind, type FinanceDocument } from "../types";

interface DocumentSheetProps {
  document: FinanceDocument;
  onClose: () => void;
}

/** Shows a document, and lets the user file it, rename it or delete it. */
export function DocumentSheet({ document, onClose }: DocumentSheetProps) {
  const { t } = useTranslation();
  const isMobile = useIsMobileViewport();
  const { update, remove } = useDocumentMutations();
  const [kind, setKind] = useState<DocumentKind>(document.kind);
  const [name, setName] = useState(document.name);
  const [documentDate, setDocumentDate] = useState(document.documentDate);
  const [note, setNote] = useState(document.note ?? "");
  const [confirmRemoval, setConfirmRemoval] = useState(false);

  const canSave = name.trim() !== "" && !update.isPending && !remove.isPending;
  const handleSubmit = (event: React.FormEvent) => {
    event.preventDefault();
    // Opened from the form of an entry, this one must not submit it.
    event.stopPropagation();
    if (!canSave) return;
    update.mutate(
      { id: document.id, details: { kind, name: name.trim(), documentDate, note } },
      { onSuccess: onClose },
    );
  };

  return (
    <>
      <Sheet open onOpenChange={(open) => !open && onClose()}>
        <SheetContent
          side={isMobile ? "bottom" : "center"}
          className={cn(
            "flex flex-col overflow-hidden sm:max-w-md",
            isMobile && "rounded-t-4xl mx-1 [--overlay-max-height:90dvh]",
          )}
        >
          <SheetHeader className="shrink-0">
            <SheetTitle>{t("documents:document")}</SheetTitle>
          </SheetHeader>
          <form onSubmit={handleSubmit} className="mt-4 flex min-h-0 flex-1 flex-col">
            <div className="min-h-0 flex-1 space-y-4 overflow-y-auto px-1 pb-1">
              <DocumentPreview document={document} />
              <div className="space-y-2">
                <Label htmlFor="document-name">{t("common:name")}</Label>
                <Input
                  id="document-name"
                  autoComplete="off"
                  maxLength={200}
                  value={name}
                  onChange={(event) => setName(event.target.value)}
                />
              </div>
              <div className="grid grid-cols-2 gap-3">
                <div className="space-y-2">
                  <Label>{t("documents:folder")}</Label>
                  <Select
                    items={DOCUMENT_KINDS.map((value) => ({
                      value,
                      label: t(`documents:kinds.${value}`),
                    }))}
                    value={kind}
                    onValueChange={(value) => value && setKind(value as DocumentKind)}
                  >
                    <SelectTrigger aria-label={t("documents:folder")}>
                      <SelectValue />
                    </SelectTrigger>
                    <SelectContent>
                      {DOCUMENT_KINDS.map((value) => (
                        <SelectItem key={value} value={value}>
                          {t(`documents:kinds.${value}`)}
                        </SelectItem>
                      ))}
                    </SelectContent>
                  </Select>
                </div>
                <div className="space-y-2">
                  <Label>{t("common:date")}</Label>
                  <DatePickerInput
                    aria-label={t("common:date")}
                    value={parseLocalDate(documentDate)}
                    onChange={(date) => date && setDocumentDate(formatDateISO(date))}
                  />
                </div>
              </div>
              <div className="space-y-2">
                <Label htmlFor="document-note">{t("documents:note")}</Label>
                <Textarea
                  id="document-note"
                  className="resize-none"
                  maxLength={2000}
                  value={note}
                  onChange={(event) => setNote(event.target.value)}
                />
              </div>
            </div>
            <SheetFooter className="shrink-0 gap-2 pt-4">
              <Button
                type="button"
                variant="outline"
                disabled={remove.isPending}
                onClick={() => setConfirmRemoval(true)}
              >
                {t("common:delete")}
              </Button>
              <Button type="submit" disabled={!canSave}>
                {update.isPending && <Spinner className="me-2 h-4 w-4" />}
                {t("common:save")}
              </Button>
            </SheetFooter>
          </form>
        </SheetContent>
      </Sheet>
      <AlertDialog open={confirmRemoval} onOpenChange={setConfirmRemoval}>
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>
              {t("documents:removeTitle", { name: document.name })}
            </AlertDialogTitle>
            <AlertDialogDescription>{t("documents:removeDescription")}</AlertDialogDescription>
          </AlertDialogHeader>
          <AlertDialogFooter>
            <AlertDialogCancel>{t("common:cancel")}</AlertDialogCancel>
            <AlertDialogAction
              variant="destructive"
              onClick={() => remove.mutate(document.id, { onSuccess: onClose })}
            >
              {t("common:delete")}
            </AlertDialogAction>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
    </>
  );
}

function DocumentPreview({ document }: { document: FinanceDocument }) {
  const { t } = useTranslation();
  const { data, isLoading, isError } = useDocumentContent(document.id);

  if (isLoading) return <Skeleton className="h-64" />;
  if (isError || !data) {
    return (
      <p className="text-muted-foreground py-8 text-center text-sm">{t("documents:openFailed")}</p>
    );
  }
  const download = async () => {
    const saved = await openFileSaveDialog(
      fromBase64(data.content, data.contentType),
      downloadName(document.name, data.contentType),
    ).catch(() => null);
    if (saved === null) toast.error(t("documents:openFailed"));
  };
  return (
    <div className="space-y-2">
      {data.contentType.startsWith("image/") ? (
        <img
          src={`data:${data.contentType};base64,${data.content}`}
          alt={document.name}
          className="bg-muted mx-auto max-h-96 w-full rounded-lg object-contain"
        />
      ) : (
        <div className="bg-muted text-muted-foreground flex h-32 items-center justify-center gap-2 rounded-lg text-sm">
          <Icons.FileText className="h-5 w-5" aria-hidden="true" />
          PDF
        </div>
      )}
      <Button type="button" variant="outline" size="sm" onClick={() => void download()}>
        <Icons.Download className="me-2 h-3.5 w-3.5" />
        {t("common:download")}
      </Button>
    </div>
  );
}
