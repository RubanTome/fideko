import { AccentColorRow } from "@/components/appearance-rows";
import { ThemePicker } from "@/components/theme-picker";
import { ThemeSelector } from "@/components/theme-selector";
import { useAuth } from "@/context/auth-context";
import { profileCommand, type ProfileSummary } from "@/features/profiles/api";
import { DeleteProfileDialog } from "@/features/profiles/delete-profile-dialog";
import { profileErrorMessage } from "@/features/profiles/error-messages";
import { ProfileAvatar } from "@/features/profiles/profile-avatar";
import { ProfileAvatarPicker } from "@/features/profiles/profile-avatar-picker";
import { useProfile } from "@/features/profiles/profile-context";
import { clearProfilePreferences } from "@/hooks/use-persistent-state";
import { reloadApplication } from "@/lib/reload-application";
import { useSettingsContext } from "@/lib/settings-provider";
import { accountErrorMessage } from "@/pages/auth/account-errors";
import { ACCOUNT_MIN_PASSWORD_LENGTH } from "@/pages/auth/account-sign-in";
import { themeSelectionUpdate } from "@/themes/selection";
import { isThemeId } from "@/themes/themes";
import { Button, Icons, Input, Label } from "@wealthfolio/ui";
import {
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from "@wealthfolio/ui/components/ui/card";
import { PasswordInput } from "@wealthfolio/ui/components/ui/password-input";
import { toast } from "@wealthfolio/ui/components/ui/use-toast";
import { useRef, useState, type FormEvent } from "react";
import { useTranslation } from "react-i18next";
import { Navigate } from "react-router-dom";
import { BaseCurrencySettings } from "../general/currency-settings";
import { LanguageRegionSettings } from "../general/language-region-settings";
import { SettingsHeader } from "../settings-header";
import { PhotoDialog } from "./photo-dialog";

export default function AccountSettingsPage() {
  const { t } = useTranslation();
  const context = useProfile();
  if (!context?.userAccounts || !context.profile)
    return <Navigate to="/settings/general" replace />;
  return (
    <div className="space-y-6">
      <SettingsHeader
        heading={t("settings:nav.items.my_account")}
        text={t("settings:account_page_description")}
      />
      <IdentityCard profile={context.profile} refresh={context.refreshProfile} />
      <StyleCard />
      <BaseCurrencySettings />
      <LanguageRegionSettings />
      <PasswordCard />
      <DeleteCard profile={context.profile} />
    </div>
  );
}

function IdentityCard({ profile, refresh }: { profile: ProfileSummary; refresh: () => void }) {
  const { t } = useTranslation();
  const [name, setName] = useState(profile.name);
  const [avatar, setAvatar] = useState(profile.avatarId);
  const [picture, setPicture] = useState<File>();
  const [busy, setBusy] = useState(false);
  const fileInput = useRef<HTMLInputElement>(null);

  async function save(command: string, payload: Record<string, unknown>) {
    setBusy(true);
    try {
      await profileCommand(command, payload, true);
      refresh();
      toast({ title: t("settings:account_saved"), variant: "success" });
      return true;
    } catch (error) {
      toast({ title: profileErrorMessage(String(error), t), variant: "destructive" });
      return false;
    } finally {
      setBusy(false);
    }
  }

  return (
    <Card>
      <CardHeader>
        <CardTitle role="heading" aria-level={2} className="text-lg">
          {t("settings:account_identity_title")}
        </CardTitle>
        <CardDescription>
          {t("settings:account_signed_in_as", { username: profile.username })}
        </CardDescription>
      </CardHeader>
      <CardContent>
        <form
          className="space-y-6"
          onSubmit={(event) => {
            event.preventDefault();
            void save("update_profile", { name: name.trim(), avatarId: avatar });
          }}
        >
          <div className="flex flex-col items-center gap-5 sm:flex-row">
            <ProfileAvatar
              id={avatar}
              photo={profile.photo}
              className="mx-0 size-24 shrink-0 rounded-full"
            />
            <div className="flex flex-wrap justify-center gap-2">
              <input
                ref={fileInput}
                type="file"
                accept="image/png,image/jpeg,image/webp"
                className="hidden"
                aria-label={t("settings:account_photo_change")}
                onChange={(event) => {
                  setPicture(event.target.files?.[0]);
                  event.target.value = "";
                }}
              />
              <Button
                type="button"
                variant="outline"
                disabled={busy}
                onClick={() => fileInput.current?.click()}
              >
                <Icons.FileImage className="size-4" />
                {t("settings:account_photo_change")}
              </Button>
              {profile.photo && (
                <Button
                  type="button"
                  variant="ghost"
                  disabled={busy}
                  onClick={() => void save("set_profile_photo", { photo: null })}
                >
                  {t("settings:account_photo_remove")}
                </Button>
              )}
            </div>
          </div>
          <div className="max-w-sm! space-y-1.5">
            <Label htmlFor="account-name">{t("auth:account.name")}</Label>
            <Input
              id="account-name"
              value={name}
              maxLength={60}
              required
              autoComplete="name"
              onChange={(event) => setName(event.target.value)}
            />
          </div>
          {!profile.photo && <ProfileAvatarPicker value={avatar} onChange={setAvatar} />}
          <Button
            type="submit"
            disabled={
              busy || !name.trim() || (name === profile.name && avatar === profile.avatarId)
            }
          >
            {t("common:profiles.saveChanges")}
          </Button>
        </form>
        {picture && (
          <PhotoDialog
            file={picture}
            busy={busy}
            onClose={() => setPicture(undefined)}
            onSave={(photo) =>
              void save("set_profile_photo", { photo }).then(
                (saved) => saved && setPicture(undefined),
              )
            }
          />
        )}
      </CardContent>
    </Card>
  );
}

function StyleCard() {
  const { t } = useTranslation();
  const { settings, updateSettings } = useSettingsContext();
  const save = (update: Parameters<typeof updateSettings>[0]) => {
    // The settings mutation already reports a failure to the user.
    updateSettings(update).catch(() => undefined);
  };
  return (
    <Card>
      <CardHeader>
        <CardTitle role="heading" aria-level={2} className="text-lg">
          {t("settings:account_style_title")}
        </CardTitle>
        <CardDescription>{t("settings:account_style_description")}</CardDescription>
      </CardHeader>
      <CardContent className="space-y-4">
        <ThemeSelector
          aria-label={t("settings:appearance_mode_title")}
          value={(settings?.theme ?? "system") as "light" | "dark" | "system"}
          onChange={(theme) => save({ theme })}
        />
        <ThemePicker
          value={settings?.themeId}
          font={settings?.font}
          onChange={(themeId) => isThemeId(themeId) && save(themeSelectionUpdate(themeId))}
        />
        <AccentColorRow
          value={settings?.accentColor}
          onChange={(accentColor) => save({ accentColor })}
        />
      </CardContent>
    </Card>
  );
}

function PasswordCard() {
  const { t } = useTranslation();
  const { accountRequest } = useAuth();
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);

  async function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const form = new FormData(event.currentTarget);
    setBusy(true);
    setError("");
    try {
      // On success the new recovery code replaces the whole page.
      await accountRequest("password", {
        currentPassword: form.get("currentPassword") as string,
        password: form.get("password") as string,
      });
    } catch (cause) {
      setError(accountErrorMessage(cause, t, "auth:account.errors.password"));
      setBusy(false);
    }
  }

  const field = {
    showLabel: t("auth:account.showPassword"),
    hideLabel: t("auth:account.hidePassword"),
    required: true,
    disabled: busy,
    maxLength: 128,
  };
  return (
    <Card>
      <CardHeader>
        <CardTitle role="heading" aria-level={2} className="text-lg">
          {t("settings:account_password_title")}
        </CardTitle>
        <CardDescription>{t("settings:account_password_description")}</CardDescription>
      </CardHeader>
      <CardContent>
        <form className="max-w-sm! space-y-4" onSubmit={(event) => void submit(event)}>
          <div className="space-y-1.5">
            <Label htmlFor="current-password">{t("auth:account.currentPassword")}</Label>
            <PasswordInput
              {...field}
              id="current-password"
              name="currentPassword"
              autoComplete="current-password"
            />
          </div>
          <div className="space-y-1.5">
            <Label htmlFor="new-password">{t("auth:account.newPassword")}</Label>
            <PasswordInput
              {...field}
              id="new-password"
              name="password"
              autoComplete="new-password"
              minLength={ACCOUNT_MIN_PASSWORD_LENGTH}
            />
            <p className="text-muted-foreground text-xs">{t("auth:account.passwordHelp")}</p>
          </div>
          {error && (
            <p role="alert" className="text-destructive text-sm">
              {error}
            </p>
          )}
          <Button type="submit" disabled={busy}>
            {t("settings:account_password_action")}
          </Button>
        </form>
      </CardContent>
    </Card>
  );
}

function DeleteCard({ profile }: { profile: ProfileSummary }) {
  const { t } = useTranslation();
  const [open, setOpen] = useState(false);
  const [error, setError] = useState("");

  async function remove(confirmation: string, proof: string) {
    setError("");
    try {
      await profileCommand("delete_profile", { profileId: profile.id, confirmation, proof }, true);
      clearProfilePreferences(profile.id);
      reloadApplication({ dashboard: true });
    } catch (cause) {
      setError(String(cause));
    }
  }

  return (
    <Card>
      <CardHeader>
        <CardTitle role="heading" aria-level={2} className="text-lg">
          {t("settings:account_delete_title")}
        </CardTitle>
        <CardDescription>{t("settings:account_delete_description")}</CardDescription>
      </CardHeader>
      <CardContent>
        <Button variant="destructive" onClick={() => setOpen(true)}>
          {t("settings:account_delete_title")}
        </Button>
        {open && (
          <DeleteProfileDialog
            profile={profile}
            error={error}
            onClose={() => setOpen(false)}
            onDelete={(confirmation, proof) => void remove(confirmation, proof)}
          />
        )}
      </CardContent>
    </Card>
  );
}
