import { useAuth } from "@/context/auth-context";
import type { ProfileSummary } from "@/features/profiles/api";
import { DEFAULT_PROFILE_AVATAR, ProfileAvatar } from "@/features/profiles/profile-avatar";
import { Button, Icons, Input, Label } from "@wealthfolio/ui";
import { PasswordInput } from "@wealthfolio/ui/components/ui/password-input";
import { useState, type FormEvent, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { accountErrorMessage } from "./account-errors";
import { AuthCard } from "./auth-card";

type Mode = "signIn" | "signUp" | "recover" | "claim" | "claimDetails";

const TITLES: Record<Mode, [title: string, description: string, submit: string]> = {
  signIn: ["auth:account.signInTitle", "auth:account.signInHelp", "auth:account.signIn"],
  signUp: ["auth:account.signUpTitle", "auth:account.signUpHelp", "auth:account.signUp"],
  recover: ["auth:account.recoverTitle", "auth:account.recoverHelp", "auth:account.reset"],
  claim: ["auth:account.claimTitle", "auth:account.claimHelp", "auth:account.continue"],
  claimDetails: [
    "auth:account.claimTitle",
    "auth:account.claimDetailsHelp",
    "auth:account.continue",
  ],
};

export const ACCOUNT_MIN_PASSWORD_LENGTH = 8;

export function AccountSignIn() {
  const { t } = useTranslation();
  const { accountRequest, signupEnabled, claimAvailable, loginError } = useAuth();
  const [mode, setMode] = useState<Mode>("signIn");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState(loginError);
  const [claimable, setClaimable] = useState<ProfileSummary[]>([]);
  const [claimed, setClaimed] = useState<ProfileSummary>();
  const [serverPassword, setServerPassword] = useState("");
  const [title, description, submitLabel] = TITLES[mode];
  const details = mode === "signUp" || mode === "claimDetails";

  function open(next: Mode) {
    setError(null);
    setServerPassword("");
    setMode(next);
  }

  async function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (busy) return;
    const form = new FormData(event.currentTarget);
    const field = (name: string) => {
      const value = form.get(name);
      return typeof value === "string" ? value : "";
    };
    setBusy(true);
    setError(null);
    try {
      const username = field("username").trim();
      const password = field("password");
      if (mode === "signIn") await accountRequest("login", { username, password });
      else if (mode === "recover")
        await accountRequest("recover", {
          username,
          password,
          recoveryCode: field("recoveryCode").trim(),
        });
      else if (mode === "claim") {
        const profiles = await accountRequest<ProfileSummary[]>("claim/profiles", {
          serverPassword: field("serverPassword"),
        });
        setServerPassword(field("serverPassword"));
        setClaimable(profiles);
        setClaimed(profiles[0]);
        setMode("claimDetails");
      } else {
        const account = { username, password, name: field("name").trim() };
        if (mode === "signUp")
          await accountRequest("register", { ...account, avatarId: DEFAULT_PROFILE_AVATAR });
        else if (claimed)
          await accountRequest("claim", {
            ...account,
            avatarId: claimed.avatarId,
            profileId: claimed.id,
            serverPassword,
            profilePassword: claimed.lockEnabled ? field("profilePassword") : null,
          });
      }
    } catch (cause) {
      const credentials =
        mode === "recover"
          ? "auth:account.errors.recovery"
          : mode === "signIn"
            ? undefined
            : "auth:account.errors.password";
      setError(accountErrorMessage(cause, t, credentials));
    } finally {
      setBusy(false);
    }
  }

  const passwordToggle = {
    showLabel: t("auth:account.showPassword"),
    hideLabel: t("auth:account.hidePassword"),
    required: true,
    disabled: busy,
  };

  return (
    <AuthCard title={t(title)} description={t(description)}>
      {/* A new form per mode: nothing typed in one is sent by another. */}
      <form
        key={mode}
        onSubmit={(event) => void submit(event)}
        className="space-y-4"
        aria-busy={busy}
      >
        {mode === "claim" && (
          <Field id="serverPassword" label={t("auth:account.serverPassword")}>
            <PasswordInput
              {...passwordToggle}
              id="serverPassword"
              name="serverPassword"
              autoComplete="off"
              autoFocus
            />
          </Field>
        )}
        {mode === "claimDetails" && claimable.length > 1 && (
          <div role="group" aria-label={t("auth:account.chooseData")} className="space-y-2">
            <p className="text-sm font-medium">{t("auth:account.chooseData")}</p>
            {claimable.map((profile) => (
              <button
                key={profile.id}
                type="button"
                aria-pressed={profile.id === claimed?.id}
                onClick={() => setClaimed(profile)}
                className="aria-pressed:border-primary aria-pressed:bg-primary/15 flex w-full items-center gap-3 rounded-2xl border p-3 text-start"
              >
                <ProfileAvatar
                  id={profile.avatarId}
                  animated={false}
                  className="mx-0 size-9 shrink-0 rounded-full"
                />
                <span className="min-w-0 truncate font-medium">{profile.name}</span>
              </button>
            ))}
          </div>
        )}
        {mode === "claimDetails" && claimed?.lockEnabled && (
          <Field id="profilePassword" label={t("auth:account.profilePassword")}>
            <PasswordInput
              {...passwordToggle}
              id="profilePassword"
              name="profilePassword"
              autoComplete="off"
            />
          </Field>
        )}
        {details && (
          <Field id="name" label={t("auth:account.name")}>
            <Input
              id="name"
              name="name"
              autoComplete="name"
              maxLength={60}
              required
              autoFocus
              disabled={busy}
            />
          </Field>
        )}
        {mode !== "claim" && (
          <Field
            id="username"
            label={t("auth:account.username")}
            help={details ? t("auth:account.usernameHelp") : undefined}
          >
            <Input
              id="username"
              name="username"
              data-testid="login-username-input"
              autoComplete="username"
              autoCapitalize="none"
              spellCheck={false}
              maxLength={32}
              required
              autoFocus={!details}
              disabled={busy}
            />
          </Field>
        )}
        {mode === "recover" && (
          <Field id="recoveryCode" label={t("auth:account.recoveryCode")}>
            <Input
              id="recoveryCode"
              name="recoveryCode"
              autoComplete="off"
              spellCheck={false}
              required
              disabled={busy}
            />
          </Field>
        )}
        {mode !== "claim" && (
          <Field
            id="password"
            label={mode === "signIn" ? t("auth:account.password") : t("auth:account.newPassword")}
            help={mode === "signIn" ? undefined : t("auth:account.passwordHelp")}
          >
            <PasswordInput
              {...passwordToggle}
              id="password"
              name="password"
              data-testid="login-password-input"
              autoComplete={mode === "signIn" ? "current-password" : "new-password"}
              minLength={mode === "signIn" ? undefined : ACCOUNT_MIN_PASSWORD_LENGTH}
              maxLength={128}
            />
          </Field>
        )}
        {error && (
          <p role="alert" className="text-destructive text-sm">
            {error}
          </p>
        )}
        <Button type="submit" className="w-full" disabled={busy} data-testid="login-submit-button">
          {busy ? t("auth:account.working") : t(submitLabel)}
        </Button>
      </form>

      <div className="text-muted-foreground flex flex-col items-center gap-1 text-sm">
        {mode === "signIn" ? (
          <>
            <Button variant="link" onClick={() => open("recover")}>
              {t("auth:account.forgot")}
            </Button>
            {signupEnabled && (
              <p>
                {t("auth:account.noAccount")}{" "}
                <Button variant="link" className="px-1" onClick={() => open("signUp")}>
                  {t("auth:account.signUp")}
                </Button>
              </p>
            )}
          </>
        ) : (
          <Button variant="link" onClick={() => open("signIn")}>
            {t("auth:account.backToSignIn")}
          </Button>
        )}
      </div>

      {claimAvailable && (mode === "signIn" || mode === "signUp") && (
        <button
          type="button"
          onClick={() => open("claim")}
          className="bg-muted hover:bg-muted/80 flex w-full items-center gap-3 rounded-2xl p-4 text-start"
        >
          <Icons.Database className="text-primary size-5 shrink-0" />
          <span className="min-w-0 flex-1 text-sm">
            <span className="block font-medium">{t("auth:account.claimBanner")}</span>
            <span className="text-muted-foreground block">{t("auth:account.claimAction")}</span>
          </span>
          <Icons.ChevronRight className="text-muted-foreground size-4 shrink-0 rtl:rotate-180" />
        </button>
      )}
    </AuthCard>
  );
}

function Field({
  id,
  label,
  help,
  children,
}: {
  id: string;
  label: string;
  help?: string;
  children: ReactNode;
}) {
  return (
    <div className="space-y-1.5">
      <Label htmlFor={id}>{label}</Label>
      {children}
      {help && <p className="text-muted-foreground text-xs">{help}</p>}
    </div>
  );
}
