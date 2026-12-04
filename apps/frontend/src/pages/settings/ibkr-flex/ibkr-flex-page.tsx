import { useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { format, parseISO } from "date-fns";

import { useAmountFormatting, useDateFormatting, useNumberFormatting } from "@wealthfolio/ui";
import { Alert, AlertDescription, AlertTitle } from "@wealthfolio/ui/components/ui/alert";
import { Badge } from "@wealthfolio/ui/components/ui/badge";
import { Button } from "@wealthfolio/ui/components/ui/button";
import {
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from "@wealthfolio/ui/components/ui/card";
import { DatePickerInput } from "@wealthfolio/ui/components/ui/date-picker-input";
import { Icons } from "@wealthfolio/ui/components/ui/icons";
import { Input } from "@wealthfolio/ui/components/ui/input";
import { Label } from "@wealthfolio/ui/components/ui/label";
import { PasswordInput } from "@wealthfolio/ui/components/ui/password-input";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@wealthfolio/ui/components/ui/select";
import { Separator } from "@wealthfolio/ui/components/ui/separator";
import { Skeleton } from "@wealthfolio/ui/components/ui/skeleton";
import { Switch } from "@wealthfolio/ui/components/ui/switch";
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from "@wealthfolio/ui/components/ui/table";
import { toast } from "@wealthfolio/ui/components/ui/use-toast";

import {
  deleteIbkrFlexToken,
  getIbkrFlexStatus,
  syncIbkrFlex,
  testIbkrFlexConnection,
  updateIbkrFlexConfig,
  type IbkrAccountLink,
  type IbkrFlexConnectionTest,
  type IbkrFlexStatus,
  type IbkrFlexSyncResult,
  type IbkrReconciliation,
} from "@/adapters";
import { useAccounts } from "@/hooks/use-accounts";
import { backendErrorText } from "@/lib/backend-error";
import { QueryKeys } from "@/lib/query-keys";
import { SettingsHeader } from "../settings-header";

const QUERY_ID_PATTERN = /^\d*$/;
const IBKR_ACCOUNT_PATTERN = /^[A-Za-z0-9]+$/;

interface DraftLink {
  ibkrAccountId: string;
  accountId: string;
}

interface Draft {
  token: string;
  queryId: string;
  startDate: string | null;
  links: DraftLink[];
  autoSync: boolean;
}

function draftFrom(status: IbkrFlexStatus): Draft {
  return {
    token: "",
    queryId: status.queryId ?? "",
    startDate: status.startDate,
    links: status.accountLinks.map((link) => ({ ...link })),
    autoSync: status.autoSync,
  };
}

function SetupGuide() {
  const { t } = useTranslation();
  const steps = [1, 2, 3, 4, 5] as const;
  return (
    <Card>
      <CardHeader>
        <CardTitle className="text-base">{t("settings:ibkr_flex.guide.title")}</CardTitle>
        <CardDescription>{t("settings:ibkr_flex.guide.description")}</CardDescription>
      </CardHeader>
      <CardContent>
        <ol className="text-muted-foreground list-decimal space-y-2 ps-5 text-sm">
          {steps.map((step) => (
            <li key={step}>{t(`settings:ibkr_flex.guide.step${step}`)}</li>
          ))}
        </ol>
      </CardContent>
    </Card>
  );
}

function ReconciliationDetails({
  reconciliation,
}: {
  reconciliation: IbkrReconciliation | undefined;
}) {
  const { t } = useTranslation();
  const { formatDecimalAmount, currencyFractionDigits } = useAmountFormatting();
  const { formatDecimal } = useNumberFormatting();
  if (!reconciliation) return null;
  const { status, cash, positions } = reconciliation;

  // Values are exact decimal strings; Intl formats them without going through a float.
  const formatCash = (value: string, currency: string) => {
    const digits = currencyFractionDigits(currency);
    return formatDecimalAmount(value, currency, {
      minimumFractionDigits: digits,
      maximumFractionDigits: Math.max(digits, 2),
    });
  };
  const formatUnits = (value: string) => formatDecimal(value, { maximumFractionDigits: 6 });
  const differs = (difference: string) => Number(difference) !== 0;

  return (
    <div className="space-y-2">
      {status === "matched" && (
        <p className="text-success flex items-center gap-1.5">
          <Icons.CheckCircle className="size-4 shrink-0" />
          {t("settings:ibkr_flex.reconciliation.matched")}
        </p>
      )}
      {status === "mismatched" && (
        <p className="text-destructive flex items-center gap-1.5">
          <Icons.AlertCircle className="size-4 shrink-0" />
          {t("settings:ibkr_flex.reconciliation.mismatched")}
        </p>
      )}
      {status === "unverified" && (
        <div className="text-warning space-y-1">
          <p className="flex items-center gap-1.5 font-medium">
            <Icons.AlertTriangle className="size-4 shrink-0" />
            {t("settings:ibkr_flex.reconciliation.unverified")}
          </p>
          <p className="text-muted-foreground">
            {t("settings:ibkr_flex.reconciliation.unverified_help")}
          </p>
        </div>
      )}
      {status !== "matched" && cash.length > 0 && (
        <Table>
          <TableHeader>
            <TableRow>
              <TableHead>{t("settings:ibkr_flex.reconciliation.currency")}</TableHead>
              <TableHead className="text-end">
                {t("settings:ibkr_flex.reconciliation.ibkr")}
              </TableHead>
              <TableHead className="text-end">
                {t("settings:ibkr_flex.reconciliation.wealthfolio")}
              </TableHead>
              <TableHead className="text-end">
                {t("settings:ibkr_flex.reconciliation.difference")}
              </TableHead>
            </TableRow>
          </TableHeader>
          <TableBody>
            {cash.map((row) => (
              <TableRow key={row.currency}>
                <TableCell>
                  <bdi>{row.currency}</bdi>
                </TableCell>
                <TableCell className="text-end tabular-nums">
                  {formatCash(row.ibkr, row.currency)}
                </TableCell>
                <TableCell className="text-end tabular-nums">
                  {formatCash(row.wealthfolio, row.currency)}
                </TableCell>
                <TableCell
                  className={`text-end tabular-nums ${differs(row.difference) ? "text-destructive" : ""}`}
                >
                  {formatCash(row.difference, row.currency)}
                </TableCell>
              </TableRow>
            ))}
          </TableBody>
        </Table>
      )}
      {status !== "matched" && positions.length > 0 && (
        <Table>
          <TableHeader>
            <TableRow>
              <TableHead>{t("settings:ibkr_flex.reconciliation.symbol")}</TableHead>
              <TableHead className="text-end">
                {t("settings:ibkr_flex.reconciliation.ibkr")}
              </TableHead>
              <TableHead className="text-end">
                {t("settings:ibkr_flex.reconciliation.wealthfolio")}
              </TableHead>
              <TableHead className="text-end">
                {t("settings:ibkr_flex.reconciliation.difference")}
              </TableHead>
            </TableRow>
          </TableHeader>
          <TableBody>
            {positions.map((row) => (
              <TableRow key={row.symbol}>
                <TableCell>
                  <bdi>{row.symbol}</bdi>
                </TableCell>
                <TableCell className="text-end tabular-nums">{formatUnits(row.ibkr)}</TableCell>
                <TableCell className="text-end tabular-nums">
                  {formatUnits(row.wealthfolio)}
                </TableCell>
                <TableCell className="text-destructive text-end tabular-nums">
                  {formatUnits(row.difference)}
                </TableCell>
              </TableRow>
            ))}
          </TableBody>
        </Table>
      )}
    </div>
  );
}

function LastSyncCard({
  lastSync,
  accountName,
}: {
  lastSync: IbkrFlexSyncResult;
  accountName: (id: string) => string;
}) {
  const { t } = useTranslation();
  const { formatDateTime } = useDateFormatting();
  const reconciliations = new Map(
    lastSync.reconciliation.map((entry) => [entry.ibkrAccountId, entry]),
  );

  return (
    <Card>
      <CardHeader>
        <CardTitle className="text-base">{t("settings:ibkr_flex.last_sync.title")}</CardTitle>
        <CardDescription>{formatDateTime(lastSync.syncedAt)}</CardDescription>
      </CardHeader>
      <CardContent className="space-y-4 text-sm">
        {lastSync.error && (
          <Alert variant="destructive">
            <Icons.AlertCircle className="size-4" />
            <AlertTitle>{t("settings:ibkr_flex.last_sync.failed")}</AlertTitle>
            <AlertDescription>{backendErrorText(lastSync.error, t)}</AlertDescription>
          </Alert>
        )}
        {lastSync.accounts.map((account) => (
          <div key={account.ibkrAccountId} className="space-y-1">
            <div className="flex flex-wrap items-center gap-2 font-medium">
              <bdi>{account.ibkrAccountId}</bdi>
              <Icons.ArrowRight className="text-muted-foreground size-3.5 rtl:rotate-180" />
              <bdi>{accountName(account.accountId)}</bdi>
            </div>
            {account.error ? (
              <p className="text-destructive">{backendErrorText(account.error, t)}</p>
            ) : (
              <p className="text-muted-foreground">
                {t("settings:ibkr_flex.last_sync.imported", { count: account.activitiesUpserted })}
                {account.needsReview > 0 &&
                  ` · ${t("settings:ibkr_flex.last_sync.needs_review", { count: account.needsReview })}`}
                {account.beforeStartDate > 0 &&
                  ` · ${t("settings:ibkr_flex.last_sync.before_start", { count: account.beforeStartDate })}`}
                {account.activitiesRemoved > 0 &&
                  ` · ${t("settings:ibkr_flex.last_sync.removed", { count: account.activitiesRemoved })}`}
              </p>
            )}
            {account.skipped.length > 0 && (
              <div className="text-muted-foreground">
                <span>{t("settings:ibkr_flex.last_sync.skipped")}</span>{" "}
                {account.skipped.map((item) => (
                  <Badge key={item.label} variant="secondary" className="me-1 mt-1">
                    <bdi>{item.label}</bdi>&nbsp;×&nbsp;{item.count}
                  </Badge>
                ))}
              </div>
            )}
            <ReconciliationDetails reconciliation={reconciliations.get(account.ibkrAccountId)} />
          </div>
        ))}
        {lastSync.unlinkedIbkrAccountIds.length > 0 && (
          <p className="text-muted-foreground">
            {t("settings:ibkr_flex.last_sync.unlinked", {
              accounts: lastSync.unlinkedIbkrAccountIds.join(", "),
            })}
          </p>
        )}
      </CardContent>
    </Card>
  );
}

export default function IbkrFlexSettingsPage() {
  const { t } = useTranslation();
  const queryClient = useQueryClient();
  const { accounts } = useAccounts();
  // Unsaved edits; null shows the stored configuration.
  const [edits, setEdits] = useState<Draft | null>(null);
  const [connectionTest, setConnectionTest] = useState<IbkrFlexConnectionTest | null>(null);

  const statusQuery = useQuery({
    queryKey: [QueryKeys.IBKR_FLEX_STATUS],
    queryFn: getIbkrFlexStatus,
  });
  const status = statusQuery.data;

  const showError = (error: unknown) =>
    toast({
      title: t("settings:ibkr_flex.error_title"),
      description: backendErrorText(error, t),
      variant: "destructive",
    });

  const saveMutation = useMutation({
    mutationFn: (current: Draft) =>
      updateIbkrFlexConfig({
        token: current.token.trim() || undefined,
        queryId: current.queryId.trim() || null,
        startDate: current.startDate,
        accountLinks: current.links
          .filter((link) => link.ibkrAccountId.trim() && link.accountId)
          .map<IbkrAccountLink>((link) => ({
            ibkrAccountId: link.ibkrAccountId.trim().toUpperCase(),
            accountId: link.accountId,
          })),
        autoSync: current.autoSync,
      }),
    onSuccess: (saved) => {
      queryClient.setQueryData([QueryKeys.IBKR_FLEX_STATUS], saved);
      setEdits(null);
      toast({ title: t("settings:ibkr_flex.saved"), variant: "success" });
    },
    onError: showError,
  });

  const deleteTokenMutation = useMutation({
    mutationFn: deleteIbkrFlexToken,
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: [QueryKeys.IBKR_FLEX_STATUS] });
      toast({ title: t("settings:ibkr_flex.token_deleted"), variant: "success" });
    },
    onError: showError,
  });

  const testMutation = useMutation({
    mutationFn: testIbkrFlexConnection,
    onSuccess: (result) => {
      setConnectionTest(result);
      toast({
        title: t("settings:ibkr_flex.test_success"),
        description: t("settings:ibkr_flex.test_accounts", {
          count: result.ibkrAccountIds.length,
          accounts: result.ibkrAccountIds.join(", "),
        }),
        variant: "success",
      });
    },
    onError: showError,
  });

  const syncMutation = useMutation({
    mutationFn: syncIbkrFlex,
    onSuccess: (result) => {
      // Activities, holdings and valuations all change after an import.
      void queryClient.invalidateQueries();
      const imported = result.accounts.reduce((sum, a) => sum + a.activitiesUpserted, 0);
      const failed = result.accounts.some((a) => a.error);
      toast({
        title: failed ? t("settings:ibkr_flex.sync_partial") : t("settings:ibkr_flex.sync_done"),
        description: t("settings:ibkr_flex.last_sync.imported", { count: imported }),
        variant: failed ? "destructive" : "success",
      });
    },
    onError: (error) => {
      void queryClient.invalidateQueries({ queryKey: [QueryKeys.IBKR_FLEX_STATUS] });
      showError(error);
    },
  });

  const accountName = useMemo(() => {
    const names = new Map(accounts.map((account) => [account.id, account.name]));
    return (id: string) => names.get(id) ?? id;
  }, [accounts]);

  const busy =
    saveMutation.isPending ||
    testMutation.isPending ||
    syncMutation.isPending ||
    deleteTokenMutation.isPending;

  const header = (
    <SettingsHeader
      heading={t("settings:nav.items.ibkr_flex")}
      text={t("settings:ibkr_flex.description")}
    />
  );

  if (statusQuery.isError) {
    return (
      <div className="space-y-6">
        {header}
        <Separator />
        <Alert variant="destructive">
          <Icons.AlertCircle className="size-4" />
          <AlertDescription>{backendErrorText(statusQuery.error, t)}</AlertDescription>
        </Alert>
      </div>
    );
  }

  if (!status) {
    return (
      <div className="space-y-6">
        {header}
        <Separator />
        <Skeleton className="h-64 w-full" />
      </div>
    );
  }

  const savedDraft = draftFrom(status);
  const draft = edits ?? savedDraft;
  const update = (patch: Partial<Draft>) => setEdits({ ...draft, ...patch });
  const updateLink = (index: number, patch: Partial<DraftLink>) =>
    update({
      links: draft.links.map((link, i) => (i === index ? { ...link, ...patch } : link)),
    });

  const queryIdValid = QUERY_ID_PATTERN.test(draft.queryId.trim());
  const linksValid = draft.links.every(
    (link) =>
      (!link.ibkrAccountId.trim() && !link.accountId) ||
      (IBKR_ACCOUNT_PATTERN.test(link.ibkrAccountId.trim()) && Boolean(link.accountId)),
  );
  const dirty = JSON.stringify(draft) !== JSON.stringify(savedDraft);
  const linkedIds = new Set(draft.links.map((link) => link.ibkrAccountId.trim().toUpperCase()));
  const unlinkedFound =
    connectionTest?.ibkrAccountIds.filter((id) => !linkedIds.has(id.toUpperCase())) ?? [];
  const configured = status.hasToken && Boolean(status.queryId) && status.accountLinks.length > 0;
  const canSync = configured && !dirty;
  // Turning it off stays possible even when the saved setup is incomplete.
  const autoSyncAllowed = configured || draft.autoSync;

  return (
    <div className="space-y-6">
      {header}
      <Separator />

      <Alert>
        <Icons.ShieldCheck className="size-4" />
        <AlertTitle>{t("settings:ibkr_flex.read_only_title")}</AlertTitle>
        <AlertDescription>{t("settings:ibkr_flex.read_only_description")}</AlertDescription>
      </Alert>

      <SetupGuide />

      <Card>
        <CardHeader>
          <CardTitle className="text-base">{t("settings:ibkr_flex.credentials_title")}</CardTitle>
        </CardHeader>
        <CardContent className="space-y-4">
          <div className="space-y-2">
            <Label htmlFor="ibkr-flex-token">{t("settings:ibkr_flex.token_label")}</Label>
            <PasswordInput
              id="ibkr-flex-token"
              showLabel={t("settings:backup_export_show")}
              hideLabel={t("settings:backup_export_hide")}
              autoComplete="off"
              spellCheck={false}
              value={draft.token}
              placeholder={
                status.hasToken
                  ? t("settings:ibkr_flex.token_saved_placeholder")
                  : t("settings:ibkr_flex.token_placeholder")
              }
              onChange={(event) => update({ token: event.target.value })}
              disabled={busy}
            />
            <p className="text-muted-foreground text-xs">{t("settings:ibkr_flex.token_help")}</p>
          </div>
          <div className="space-y-2">
            <Label htmlFor="ibkr-flex-query">{t("settings:ibkr_flex.query_id_label")}</Label>
            <Input
              id="ibkr-flex-query"
              inputMode="numeric"
              value={draft.queryId}
              onChange={(event) => update({ queryId: event.target.value })}
              aria-invalid={!queryIdValid}
              disabled={busy}
            />
            {!queryIdValid && (
              <p className="text-destructive text-xs">{t("settings:ibkr_flex.query_id_invalid")}</p>
            )}
          </div>
          <div className="space-y-2">
            <Label>{t("settings:ibkr_flex.start_date_label")}</Label>
            <DatePickerInput
              value={draft.startDate ? parseISO(draft.startDate) : undefined}
              onChange={(date) => update({ startDate: date ? format(date, "yyyy-MM-dd") : null })}
              disabled={busy}
            />
            <p className="text-muted-foreground text-xs">
              {t("settings:ibkr_flex.start_date_help")}
            </p>
          </div>
        </CardContent>
      </Card>

      <Card>
        <CardHeader>
          <CardTitle className="text-base">{t("settings:ibkr_flex.links_title")}</CardTitle>
          <CardDescription>{t("settings:ibkr_flex.links_description")}</CardDescription>
        </CardHeader>
        <CardContent className="space-y-3">
          {draft.links.map((link, index) => (
            <div key={index} className="flex flex-wrap items-center gap-2">
              <Input
                className="w-40"
                aria-label={t("settings:ibkr_flex.ibkr_account_label")}
                placeholder="U1234567"
                value={link.ibkrAccountId}
                onChange={(event) => updateLink(index, { ibkrAccountId: event.target.value })}
                disabled={busy}
              />
              <Icons.ArrowRight className="text-muted-foreground size-4 rtl:rotate-180" />
              <Select
                value={link.accountId || null}
                items={accounts.map((account) => ({ value: account.id, label: account.name }))}
                onValueChange={(value) => {
                  if (value !== null) updateLink(index, { accountId: value });
                }}
                disabled={busy}
              >
                <SelectTrigger
                  className="min-w-48 flex-1"
                  aria-label={t("settings:ibkr_flex.local_account_label")}
                >
                  <SelectValue placeholder={t("settings:ibkr_flex.local_account_placeholder")} />
                </SelectTrigger>
                <SelectContent>
                  {accounts.map((account) => (
                    <SelectItem key={account.id} value={account.id}>
                      {account.name}
                    </SelectItem>
                  ))}
                </SelectContent>
              </Select>
              <Button
                variant="ghost"
                size="icon"
                aria-label={t("settings:ibkr_flex.remove_link")}
                onClick={() => update({ links: draft.links.filter((_, i) => i !== index) })}
                disabled={busy}
              >
                <Icons.Trash className="size-4" />
              </Button>
            </div>
          ))}
          {!linksValid && (
            <p className="text-destructive text-xs">{t("settings:ibkr_flex.links_invalid")}</p>
          )}
          <div className="flex flex-wrap gap-2">
            <Button
              variant="outline"
              size="sm"
              onClick={() =>
                update({ links: [...draft.links, { ibkrAccountId: "", accountId: "" }] })
              }
              disabled={busy}
            >
              <Icons.Plus className="me-1 size-4" />
              {t("settings:ibkr_flex.add_link")}
            </Button>
            {unlinkedFound.map((id) => (
              <Button
                key={id}
                variant="outline"
                size="sm"
                onClick={() =>
                  update({ links: [...draft.links, { ibkrAccountId: id, accountId: "" }] })
                }
                disabled={busy}
              >
                <Icons.Plus className="me-1 size-4" />
                <bdi>{id}</bdi>
              </Button>
            ))}
          </div>
        </CardContent>
      </Card>

      <Card>
        <CardContent className="space-y-2 pt-6">
          <div className="flex items-center justify-between gap-4">
            <Label htmlFor="ibkr-flex-auto-sync">{t("settings:ibkr_flex.auto_sync_label")}</Label>
            <Switch
              id="ibkr-flex-auto-sync"
              checked={draft.autoSync}
              onCheckedChange={(checked) => update({ autoSync: checked })}
              disabled={busy || !autoSyncAllowed}
              aria-describedby={
                configured
                  ? "ibkr-flex-auto-sync-help"
                  : "ibkr-flex-auto-sync-help ibkr-flex-auto-sync-requires"
              }
            />
          </div>
          <p id="ibkr-flex-auto-sync-help" className="text-muted-foreground text-xs">
            {t("settings:ibkr_flex.auto_sync_help")}
          </p>
          {!configured && (
            <p id="ibkr-flex-auto-sync-requires" className="text-muted-foreground text-xs">
              {t("settings:ibkr_flex.auto_sync_requires")}
            </p>
          )}
        </CardContent>
      </Card>

      <div className="flex flex-wrap gap-2">
        <Button
          onClick={() => saveMutation.mutate(draft)}
          disabled={busy || !dirty || !queryIdValid || !linksValid}
        >
          {saveMutation.isPending && <Icons.Spinner className="me-2 size-4 animate-spin" />}
          {t("settings:ibkr_flex.save")}
        </Button>
        <Button
          variant="outline"
          onClick={() => testMutation.mutate()}
          disabled={busy || dirty || !status.hasToken || !status.queryId}
        >
          {testMutation.isPending && <Icons.Spinner className="me-2 size-4 animate-spin" />}
          {t("settings:ibkr_flex.test")}
        </Button>
        <Button variant="outline" onClick={() => syncMutation.mutate()} disabled={busy || !canSync}>
          {syncMutation.isPending ? (
            <Icons.Spinner className="me-2 size-4 animate-spin" />
          ) : (
            <Icons.Refresh className="me-2 size-4" />
          )}
          {syncMutation.isPending ? t("settings:ibkr_flex.syncing") : t("settings:ibkr_flex.sync")}
        </Button>
        {status.hasToken && (
          <Button
            variant="ghost"
            className="text-destructive"
            onClick={() => deleteTokenMutation.mutate()}
            disabled={busy}
          >
            {t("settings:ibkr_flex.delete_token")}
          </Button>
        )}
      </div>
      {dirty && (
        <p className="text-muted-foreground text-xs">{t("settings:ibkr_flex.save_first")}</p>
      )}
      {syncMutation.isPending && (
        <Alert role="status">
          <Icons.Spinner className="size-4 animate-spin" />
          <AlertTitle>{t("settings:ibkr_flex.syncing")}</AlertTitle>
          <AlertDescription>{t("settings:ibkr_flex.sync_in_progress")}</AlertDescription>
        </Alert>
      )}

      {status.lastSync && <LastSyncCard lastSync={status.lastSync} accountName={accountName} />}
    </div>
  );
}
