import {
  api,
  createAccount,
  restoreSpendingSettings,
  type SpendingSettings,
  uniqueName,
  updateSettings,
  useSpendingAccounts,
} from "./api";
import { expect, test } from "./fixtures";
import { completeOnboardingIfNeeded, gotoAppPath } from "./helpers";

test("regular payments are recorded, confirmed and planned over the year", async ({ page }) => {
  await completeOnboardingIfNeeded(page);
  const previousSettings = await updateSettings(page, { timezone: "UTC" });
  const account = await createAccount(page, {
    name: uniqueName("Household"),
    accountType: "CASH",
    currency: "CAD",
  });
  const previousSpending = await useSpendingAccounts(page, [account.id]);
  const names = { rent: uniqueName("Rent"), power: uniqueName("Power") };
  try {
    const main = page.getByRole("main");
    const card = page.getByRole("dialog");
    await gotoAppPath(page, "/spending/recurring");

    // Same amount every time and due today: recorded at once.
    await main.getByRole("button", { name: "Add", exact: true }).click();
    await card.getByLabel("Name", { exact: true }).fill(names.rent);
    await card.getByLabel("Amount (CAD)").fill("1200");
    await card.getByRole("button", { name: "Pick a category" }).click();
    await page.getByPlaceholder(/Search/).fill("Condominium");
    await page.getByRole("option", { name: /Condominium Fees/ }).click();
    await page.screenshot({ path: test.info().outputPath("form.png") });
    await card.getByRole("button", { name: "Add", exact: true }).click();
    await expect(card).toBeHidden();
    await expect(main.getByText(/Every month · next on/)).toBeVisible();

    // An amount that varies waits for the user.
    await main.getByRole("button", { name: "Add", exact: true }).click();
    await card.getByLabel("Name", { exact: true }).fill(names.power);
    await card.getByLabel("Amount (CAD)").fill("90");
    await card.getByRole("switch", { name: "Same amount every time" }).click();
    await card.getByRole("button", { name: "Add", exact: true }).click();
    await expect(card).toBeHidden();
    await main.getByLabel(`Amount of ${names.power}`).fill("104.50");
    await page.screenshot({ path: test.info().outputPath("recurring.png"), fullPage: true });
    await main.getByRole("button", { name: "Confirm", exact: true }).click();
    await expect(main.getByText("To confirm")).toBeHidden();

    await gotoAppPath(page, "/spending/year");
    const thisMonth = new Date().getUTCMonth();
    const spending = main.getByRole("row", { name: /^Spending/ });
    // The first two cells are the name and the year's total.
    await expect(spending.getByRole("cell").nth(1 + thisMonth)).toHaveText(/^1,30[45]$/);
    await main.getByRole("button", { name: "Housing" }).click();
    await expect(main.getByRole("row", { name: /^Condominium Fees/ })).toBeVisible();
    await page.screenshot({ path: test.info().outputPath("year.png"), fullPage: true });
    await main.getByRole("button", { name: "Next year" }).click();
    await expect(spending.getByRole("cell").nth(1)).toContainText("1,290");

    await page.setViewportSize({ width: 390, height: 844 });
    await page.screenshot({ path: test.info().outputPath("year-phone.png") });
    await expect
      .poll(() => page.evaluate(() => document.documentElement.scrollWidth <= innerWidth))
      .toBe(true);
    await gotoAppPath(page, "/spending/recurring");
    await expect(main.getByText(names.rent)).toBeVisible();
    await page.screenshot({ path: test.info().outputPath("recurring-phone.png") });
    await page.setViewportSize({ width: 1280, height: 900 });

    for (const name of [names.rent, names.power]) {
      await main.getByRole("button", { name: `Remove ${name}` }).click();
      await page.getByRole("alertdialog").getByRole("button", { name: "Remove" }).click();
      await expect(main.getByText(name)).toBeHidden();
    }
  } finally {
    await restoreSpendingSettings(page, previousSpending);
    await updateSettings(page, previousSettings);
  }
});

test("a new expense can repeat", async ({ page }) => {
  await completeOnboardingIfNeeded(page);
  const account = await createAccount(page, {
    name: uniqueName("Repeats"),
    accountType: "CASH",
    currency: "CAD",
  });
  const previousSpending = await useSpendingAccounts(page, [account.id]);
  const name = uniqueName("Internet");
  try {
    await gotoAppPath(page, "/spending/transactions/new?type=WITHDRAWAL");
    const card = page.getByRole("dialog");
    await card.getByRole("textbox", { name: /Amount/ }).fill("59");
    await card.getByRole("combobox", { name: "How often" }).click();
    await page.getByRole("option", { name: "Every month" }).click();
    await card.getByLabel(/Notes/).fill(name);
    await page.screenshot({ path: test.info().outputPath("expense.png") });
    await card.getByRole("button", { name: "Create", exact: true }).click();
    await expect(card).toBeHidden();

    await gotoAppPath(page, "/spending/recurring");
    const main = page.getByRole("main");
    await expect(main.getByText(name)).toBeVisible();
    await main.getByRole("button", { name: `Remove ${name}` }).click();
    await page.getByRole("alertdialog").getByRole("button", { name: "Remove" }).click();
    await expect(main.getByText(name)).toBeHidden();
  } finally {
    await restoreSpendingSettings(page, previousSpending);
  }
});

test("an account left out of spending can be picked, and then counts", async ({ page }) => {
  await completeOnboardingIfNeeded(page);
  const tracked = await createAccount(page, {
    name: uniqueName("Tracked"),
    accountType: "CASH",
    currency: "CAD",
  });
  const name = uniqueName("Left out");
  const leftOut = await createAccount(page, { name, accountType: "CASH", currency: "CAD" });
  const previousSpending = await useSpendingAccounts(page, [tracked.id]);
  try {
    await gotoAppPath(page, "/spending/transactions/new?type=WITHDRAWAL");
    const card = page.getByRole("dialog");
    await card.getByRole("combobox", { name: "Account" }).click();
    await page.getByRole("option", { name: new RegExp(name) }).click();
    await card.getByRole("textbox", { name: /Amount/ }).fill("7");
    await card.getByRole("button", { name: "Create", exact: true }).click();
    await expect(card).toBeHidden();
    const settings = await api<SpendingSettings>(page, "GET", "/spending/settings");
    expect(settings.accountIds).toEqual([tracked.id, leftOut.id]);
  } finally {
    await restoreSpendingSettings(page, previousSpending);
  }
});

test("a new bank account is offered for expenses at once", async ({ page }) => {
  await completeOnboardingIfNeeded(page);
  const previousSpending = await useSpendingAccounts(page, []);
  const name = uniqueName("New bank");
  try {
    await createAccount(page, { name, accountType: "CASH", currency: "CAD" });
    await gotoAppPath(page, "/spending/transactions/new?type=WITHDRAWAL");
    await expect(page.getByRole("dialog").getByRole("combobox", { name: "Account" })).toContainText(
      name,
    );
  } finally {
    await restoreSpendingSettings(page, previousSpending);
  }
});
