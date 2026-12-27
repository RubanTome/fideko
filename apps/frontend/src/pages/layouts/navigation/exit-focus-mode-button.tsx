import { Button, Icons } from "@wealthfolio/ui";
import { useTranslation } from "react-i18next";
import { useNavigationMode } from "./navigation-mode-context";

/** Way out of focus mode, which hides the navigation; renders nothing otherwise. */
export function ExitFocusModeButton() {
  const { t } = useTranslation();
  const { isFocusMode, toggleFocusMode } = useNavigationMode();
  if (!isFocusMode) return null;

  return (
    <Button
      variant="secondary"
      size="icon-xs"
      className="rounded-full"
      onClick={toggleFocusMode}
      aria-label={t("common:component.exit_focus_mode")}
    >
      <Icons.Fullscreen className="size-5" />
    </Button>
  );
}
