import { AccountRequestError } from "@/context/auth-context";
import type { TFunction } from "i18next";

const ERROR_KEYS: Record<string, string> = {
  INVALID_CREDENTIALS: "auth:account.errors.credentials",
  TOO_MANY_ATTEMPTS: "auth:account.errors.tooMany",
  USERNAME_TAKEN: "auth:account.errors.usernameTaken",
  INVALID_USERNAME: "auth:account.usernameHelp",
  INVALID_DETAILS: "auth:account.errors.details",
  SIGNUP_CLOSED: "auth:account.errors.signupClosed",
};

/** `credentials` names the message for a refused password or code in this form. */
export function accountErrorMessage(
  error: unknown,
  t: TFunction,
  credentials = "auth:account.errors.credentials",
): string {
  const code = error instanceof AccountRequestError ? error.message : "";
  if (code === "INVALID_CREDENTIALS") return t(credentials);
  return t(ERROR_KEYS[code] ?? "auth:account.errors.generic");
}
