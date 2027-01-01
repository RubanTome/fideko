import { useState } from "react";
import { useTranslation } from "react-i18next";

import {
  Button,
  Card,
  Empty,
  EmptyContent,
  EmptyDescription,
  EmptyHeader,
  EmptyMedia,
  EmptyTitle,
  Icons,
  Input,
  Page,
  PageContent,
  PageHeader,
  PrivacyAmount,
  Skeleton,
  Spinner,
  useDateFormatting,
} from "@wealthfolio/ui";

import { CategoryIconTile } from "@/features/spending/components/category-chips";
import { useBackNavigation } from "@/pages/layouts/mobile-stack/use-mobile-stack";

import { DocumentSheet } from "../components/document-sheet";
import { useDocumentPicker } from "../hooks/use-document-picker";
import { useDocuments } from "../hooks/use-documents";
import { DOCUMENT_KINDS, type DocumentKind, type FinanceDocument } from "../types";

const KIND_ICONS: Record<DocumentKind, string> = {
  receipt: "Receipt",
  invoice: "FileText",
  contract: "Briefcase",
  statement: "Building",
  tax: "Banknote",
  insurance: "Shield",
  other: "MoreHorizontal",
};

/** Every financial paper of the user in one place, sorted into folders. */
export default function DocumentsPage() {
  const { t } = useTranslation();
  const goBack = useBackNavigation();
  const { documents, isLoading, isError } = useDocuments();
  const [pickedFolder, setPickedFolder] = useState<DocumentKind | null>(null);
  const [search, setSearch] = useState("");
  const [opened, setOpened] = useState<FinanceDocument | null>(null);

  const count = (kind: DocumentKind) => documents.filter((item) => item.kind === kind).length;
  const folders = DOCUMENT_KINDS.filter((kind) => count(kind) > 0);
  // A folder disappears with its last document.
  const folder = pickedFolder && folders.includes(pickedFolder) ? pickedFolder : null;
  const words = search.trim().toLowerCase();
  const shown = documents.filter(
    (item) =>
      (!folder || item.kind === folder) &&
      [item.name, item.note, item.activity?.notes].some((text) =>
        (text ?? "").toLowerCase().includes(words),
      ),
  );

  const picker = useDocumentPicker({ kind: folder ?? undefined, onAdded: setOpened });
  const addButton = (
    <Button size="sm" disabled={picker.isPending} onClick={picker.pick}>
      {picker.isPending ? (
        <Spinner className="me-2 h-3.5 w-3.5" />
      ) : (
        <Icons.Plus className="me-2 h-3.5 w-3.5" />
      )}
      {t("common:add")}
    </Button>
  );

  return (
    <Page>
      <PageHeader
        heading={t("documents:title")}
        text={t("documents:subtitle")}
        onBack={goBack}
        actions={documents.length > 0 && addButton}
      />
      <PageContent className="space-y-4">
        {picker.input}
        {isLoading ? (
          <Skeleton className="h-48" />
        ) : isError ? (
          <p className="text-muted-foreground py-8 text-center text-sm">
            {t("documents:loadFailed")}
          </p>
        ) : documents.length === 0 ? (
          <Empty>
            <EmptyHeader>
              <EmptyMedia variant="icon">
                <Icons.Folder />
              </EmptyMedia>
              <EmptyTitle>{t("documents:emptyTitle")}</EmptyTitle>
              <EmptyDescription>{t("documents:emptyDescription")}</EmptyDescription>
            </EmptyHeader>
            <EmptyContent>{addButton}</EmptyContent>
          </Empty>
        ) : (
          <>
            <Input
              type="search"
              className="sm:max-w-xs"
              placeholder={t("common:search_placeholder")}
              aria-label={t("common:search")}
              value={search}
              onChange={(event) => setSearch(event.target.value)}
            />
            <div className="flex flex-wrap gap-2" role="group" aria-label={t("documents:folder")}>
              <FolderButton
                label={t("documents:all")}
                count={documents.length}
                active={folder === null}
                onClick={() => setPickedFolder(null)}
              />
              {folders.map((kind) => (
                <FolderButton
                  key={kind}
                  label={t(`documents:kinds.${kind}`)}
                  count={count(kind)}
                  active={folder === kind}
                  onClick={() => setPickedFolder(kind)}
                />
              ))}
            </div>
            {shown.length === 0 ? (
              <p className="text-muted-foreground py-8 text-center text-sm">
                {t("documents:noMatch")}
              </p>
            ) : (
              <Card className="divide-border divide-y overflow-hidden p-0">
                {shown.map((document) => (
                  <DocumentRow
                    key={document.id}
                    document={document}
                    onOpen={() => setOpened(document)}
                  />
                ))}
              </Card>
            )}
          </>
        )}
      </PageContent>
      {opened && (
        <DocumentSheet key={opened.id} document={opened} onClose={() => setOpened(null)} />
      )}
    </Page>
  );
}

function FolderButton({
  label,
  count,
  active,
  onClick,
}: {
  label: string;
  count: number;
  active: boolean;
  onClick: () => void;
}) {
  return (
    <Button
      size="sm"
      variant={active ? "default" : "outline"}
      aria-pressed={active}
      onClick={onClick}
    >
      {label}
      <span className="ms-1.5 tabular-nums opacity-70">{count}</span>
    </Button>
  );
}

function DocumentRow({ document, onOpen }: { document: FinanceDocument; onOpen: () => void }) {
  const { t } = useTranslation();
  const formatting = useDateFormatting();
  const [year, month, day] = document.documentDate.split("-").map(Number);
  const details = [
    formatting.formatCalendarDate(
      { year, month, day },
      { day: "numeric", month: "short", year: "numeric" },
    ),
    t(`documents:kinds.${document.kind}`),
    document.activity?.notes || document.note,
  ].filter(Boolean);

  return (
    <button
      type="button"
      className="hover:bg-muted/50 flex w-full items-center gap-3 px-4 py-3 text-start"
      onClick={onOpen}
    >
      <CategoryIconTile icon={KIND_ICONS[document.kind]} color={null} />
      <span className="min-w-0 flex-1">
        <span className="block truncate text-sm font-medium">{document.name}</span>
        <span className="text-muted-foreground block truncate text-xs">{details.join(" · ")}</span>
      </span>
      {document.activity?.amount && (
        <span className="shrink-0 text-sm font-medium tabular-nums">
          <PrivacyAmount
            value={Math.abs(Number(document.activity.amount))}
            currency={document.activity.currency}
          />
        </span>
      )}
      <Icons.ChevronRight
        className="h-4 w-4 shrink-0 opacity-50 rtl:rotate-180"
        aria-hidden="true"
      />
    </button>
  );
}
