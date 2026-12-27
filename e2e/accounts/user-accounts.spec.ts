import { expect, test, type BrowserContext, type Page } from "@playwright/test";

const PASSWORD = "correct horse battery";
const NEW_PASSWORD = "staple correct horse";

// The server allows a burst of five sign-ins and five account requests per address:
// one more of either here would be refused.

async function onboard(context: BrowserContext) {
  const response = await context.request.put("/api/v1/settings", {
    data: {
      baseCurrency: "EUR",
      timezone: "UTC",
      onboardingCompleted: true,
      theme: "light",
      language: "en",
      autoUpdateCheckEnabled: false,
    },
  });
  expect(response.ok(), `Settings: ${response.status()}`).toBeTruthy();
}

async function saveRecoveryCode(page: Page) {
  const code = (await page.getByTestId("recovery-code").innerText()).trim();
  expect(code.length).toBeGreaterThan(15);
  await page.getByTestId("recovery-code-saved").click();
  await expect(page.getByTestId("recovery-code")).toBeHidden();
  return code;
}

async function signUp(page: Page, name: string, username: string) {
  await page.goto("/");
  await page.getByRole("button", { name: "Create an account" }).click();
  await page.getByLabel("Display name").fill(name);
  await page.getByLabel("Username").fill(username);
  await page.getByLabel("New password").fill(PASSWORD);
  await page.getByTestId("login-submit-button").click();
  return saveRecoveryCode(page);
}

async function signIn(page: Page, username: string, password: string) {
  await page.goto("/");
  await page.getByTestId("login-username-input").fill(username);
  await page.getByTestId("login-password-input").fill(password);
  await page.getByTestId("login-submit-button").click();
}

const accounts = async (context: BrowserContext) =>
  (await (await context.request.get("/api/v1/accounts")).json()) as { name: string }[];

test("two people keep separate finances and manage their own account", async ({ browser }) => {
  const alice = await browser.newContext();
  const alicePage = await alice.newPage();
  await signUp(alicePage, "Alice", "Alice");
  await onboard(alice);
  const created = await alice.request.post("/api/v1/accounts", {
    data: {
      name: "Alice's broker",
      accountType: "SECURITIES",
      currency: "EUR",
      isDefault: true,
      isActive: true,
      trackingMode: "TRANSACTIONS",
    },
  });
  expect(created.ok()).toBeTruthy();

  const bob = await browser.newContext();
  const bobPage = await bob.newPage();
  const bobCode = await signUp(bobPage, "Bob", "bob");
  await onboard(bob);
  expect(await accounts(alice)).toHaveLength(1);
  expect(await accounts(bob)).toHaveLength(0);

  // Personal style: only Alice sees it.
  await alicePage.goto("/settings/account");
  await expect(alicePage.getByText("alice", { exact: false }).first()).toBeVisible();
  await alicePage.getByRole("button", { name: "Violet" }).click();
  await expect(alicePage.locator("html")).toHaveAttribute("data-accent", "violet");
  await alicePage.reload();
  await expect(alicePage.locator("html")).toHaveAttribute("data-accent", "violet");

  // A photo, cropped in the browser.
  await alicePage.locator('input[type="file"]').setInputFiles("apps/frontend/public/logo-gold.png");
  await alicePage.getByRole("button", { name: "Use this photo" }).click();
  await expect(alicePage.getByRole("button", { name: "Remove the photo" })).toBeVisible();
  await alicePage.screenshot({ path: test.info().outputPath("account.png"), fullPage: true });

  await bobPage.goto("/settings/account");
  await expect(bobPage.getByRole("heading", { name: "Password", exact: true })).toBeVisible();
  await expect(bobPage.locator("html")).not.toHaveAttribute("data-accent", "violet");
  await expect(bobPage.getByText("Alice")).toHaveCount(0);

  // Changing the password signs the other device out and gives a new code.
  const phone = await browser.newContext({ viewport: { width: 390, height: 844 } });
  const phonePage = await phone.newPage();
  await signIn(phonePage, "bob", PASSWORD);
  await expect(phonePage.locator(".app-shell").first()).toBeVisible();
  await phonePage.goto("/settings/account");
  await phonePage.screenshot({ path: test.info().outputPath("phone.png"), fullPage: true });

  await bobPage.getByLabel("Current password").fill(PASSWORD);
  await bobPage.getByLabel("New password").fill(NEW_PASSWORD);
  await bobPage.getByRole("button", { name: "Change password" }).click();
  const newCode = await saveRecoveryCode(bobPage);
  expect(newCode).not.toBe(bobCode);
  expect((await bob.request.get("/api/v1/accounts")).ok()).toBeTruthy();
  expect((await phone.request.get("/api/v1/accounts")).status()).toBe(401);

  // Forgotten password: the old code no longer works, the new one does.
  await phonePage.goto("/");
  await phonePage.getByRole("button", { name: "Forgot password?" }).click();
  await phonePage.getByLabel("Username").fill("bob");
  await phonePage.getByLabel("Recovery code").fill(bobCode);
  await phonePage.getByLabel("New password").fill(PASSWORD);
  await phonePage.getByTestId("login-submit-button").click();
  await expect(phonePage.getByRole("alert")).toBeVisible();
  await phonePage.getByLabel("Recovery code").fill(newCode);
  await phonePage.getByLabel("New password").fill(PASSWORD);
  await phonePage.getByTestId("login-submit-button").click();
  await saveRecoveryCode(phonePage);
  await expect(phonePage.locator(".app-shell").first()).toBeVisible();
  expect((await bob.request.get("/api/v1/accounts")).status()).toBe(401);

  // Deleting Bob leaves Alice untouched.
  await phonePage.goto("/settings/account");
  await phonePage.getByRole("button", { name: "Delete my account" }).click();
  const dialog = phonePage.getByRole("dialog");
  await dialog.getByRole("textbox").first().fill("Bob");
  await dialog.locator('input[type="password"]').fill(PASSWORD);
  await dialog
    .getByRole("button", { name: /delete/i })
    .last()
    .click();
  await expect(phonePage.getByRole("heading", { name: "Welcome back" })).toBeVisible();
  await signIn(phonePage, "bob", PASSWORD);
  await expect(phonePage.getByRole("alert")).toHaveText("Incorrect username or password.");
  expect(await accounts(alice)).toHaveLength(1);

  // Signing out ends the session on the server too.
  const cookies = await alice.cookies();
  await alicePage.goto("/dashboard");
  await alicePage
    .getByRole("button", { name: /Profile menu|Alice/ })
    .first()
    .click();
  await alicePage.getByRole("menuitem", { name: /log ?out|sign out/i }).click();
  await expect(alicePage.getByRole("heading", { name: "Welcome back" })).toBeVisible();
  await alice.addCookies(cookies);
  expect((await alice.request.get("/api/v1/accounts")).status()).toBe(401);
});

test("the sign-in page does not say which usernames exist", async ({ browser }) => {
  const visitor = await browser.newContext();
  const page = await visitor.newPage();
  await signIn(page, "nobody", PASSWORD);
  await expect(page.getByRole("alert")).toHaveText("Incorrect username or password.");
  expect((await visitor.request.get("/api/v1/accounts")).status()).toBe(401);
});
