import {
  createAccount,
  createActivity,
  deposit,
  restoreSpendingSettings,
  uniqueName,
  updateSettings,
  useSpendingAccounts,
} from "./api";
import { expect, test } from "./fixtures";
import { completeOnboardingIfNeeded, gotoAppPath } from "./helpers";

test("the overview sums up income, expenses and bank accounts", async ({ page }) => {
  await completeOnboardingIfNeeded(page);
  // The month and the year of the report are calendar ones in this timezone.
  const previousSettings = await updateSettings(page, { timezone: "UTC" });
  const name = uniqueName("Everyday account");
  const currency = "CAD";
  const account = await createAccount(page, { name, accountType: "CASH", currency });
  const previousSpending = await useSpendingAccounts(page, [account.id]);
  try {
    await deposit(page, account.id, 5000, currency);
    await createActivity(page, {
      accountId: account.id,
      activityType: "WITHDRAWAL",
      activityDate: new Date().toISOString(),
      amount: 1250.5,
      currency,
    });

    await gotoAppPath(page, "/");
    const main = page.getByRole("main");
    await expect(main.getByRole("row", { name: /^Income/ })).toContainText("5,000.00");
    await expect(main.getByRole("row", { name: /^Expenses/ })).toContainText("1,250.50");
    // Spending is pointed at this account alone, so what is left is its balance.
    await expect(main.getByRole("row", { name: /^Savings/ })).toContainText("3,749.50");
    await expect(main.getByRole("link", { name: /Uncategorized/ })).toContainText("1,250.50");
    await page.screenshot({ path: test.info().outputPath("overview.png"), fullPage: true });
    await page.setViewportSize({ width: 390, height: 844 });
    await page.screenshot({ path: test.info().outputPath("overview-phone.png") });
    await expect
      .poll(() => page.evaluate(() => document.documentElement.scrollWidth <= innerWidth))
      .toBe(true);
    await page.setViewportSize({ width: 1280, height: 900 });

    await gotoAppPath(page, "/banking");
    const row = main.getByRole("link", { name: new RegExp(name) });
    await expect(row).toContainText("3,749.50");
    await row.click();
    await expect(page).toHaveURL(new RegExp(`/accounts/${account.id}`));
  } finally {
    await restoreSpendingSettings(page, previousSpending);
    await updateSettings(page, previousSettings);
  }
});

test("links to the former dashboard tabs open the pages that replaced them", async ({ page }) => {
  await completeOnboardingIfNeeded(page);
  const account = await createAccount(page, {
    name: uniqueName("Old links"),
    accountType: "CASH",
  });
  const previousSpending = await useSpendingAccounts(page, [account.id]);
  try {
    for (const [from, to] of [
      ["/dashboard?tab=net-worth", "/net-worth"],
      ["/?tab=investments", "/dashboard"],
      ["/?tab=spending&spendingInterval=YTD", "/cashflow"],
    ]) {
      await gotoAppPath(page, from);
      await expect.poll(() => new URL(page.url()).pathname).toBe(to);
    }
    // The rest of the link still applies: the page opens on the year, not its default month.
    await expect(
      page.getByRole("button", { name: "YTD", exact: true }).filter({ visible: true }),
    ).toHaveAttribute("aria-pressed", "true");
  } finally {
    await restoreSpendingSettings(page, previousSpending);
  }
});
