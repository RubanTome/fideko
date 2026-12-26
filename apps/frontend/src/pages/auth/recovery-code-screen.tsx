import { reloadApplication } from "@/lib/reload-application";
import { Button, Icons } from "@wealthfolio/ui";
import { copyText } from "@wealthfolio/ui/lib/clipboard";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { AuthCard } from "./auth-card";

/** Shows a new recovery code once, before opening the account. */
export function RecoveryCodeScreen({ code }: { code: string }) {
  const { t } = useTranslation();
  const [copied, setCopied] = useState(false);
  return (
    <AuthCard title={t("auth:account.recoveryTitle")} description={t("auth:account.recoveryHelp")}>
      <div className="space-y-4">
        <code
          data-testid="recovery-code"
          className="bg-muted block rounded-2xl p-4 text-center font-mono text-base leading-7 tracking-wide break-words select-all"
        >
          {code}
        </code>
        <Button
          type="button"
          variant="outline"
          className="w-full"
          onClick={() =>
            void copyText(code).then(
              () => setCopied(true),
              () => setCopied(false),
            )
          }
        >
          {copied ? <Icons.Check className="size-4" /> : <Icons.Copy className="size-4" />}
          <span aria-live="polite">
            {copied ? t("auth:account.copied") : t("auth:account.copy")}
          </span>
        </Button>
        <Button
          type="button"
          className="w-full"
          data-testid="recovery-code-saved"
          onClick={() => reloadApplication({ dashboard: true })}
        >
          {t("auth:account.saved")}
        </Button>
      </div>
    </AuthCard>
  );
}
