import { expect, test, type Locator } from "./fixtures";
import { restoreSpendingSettings, seedSpendingAccounts } from "./api";
import { completeOnboardingIfNeeded, gotoAppPath } from "./helpers";

test.use({
  viewport: { width: 390, height: 844 },
  userAgent:
    "Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Mobile/15E148 Safari/604.1",
  hasTouch: true,
});

// Header icon buttons look 36px on phones; an invisible ::after layer gives them a
// larger tap area. Measure that area, not the visible circle.
async function tapArea(control: Locator) {
  return control.evaluate((element) => {
    const rect = element.getBoundingClientRect();
    const layer = getComputedStyle(element, "::after");
    const covers = layer.position === "absolute";
    return {
      width: Math.max(rect.width, covers ? parseFloat(layer.width) : 0),
      height: Math.max(rect.height, covers ? parseFloat(layer.height) : 0),
    };
  });
}

let seeded: Awaited<ReturnType<typeof seedSpendingAccounts>> | undefined;

test.beforeEach(async ({ page }) => {
  await completeOnboardingIfNeeded(page);
  seeded = await seedSpendingAccounts(page, "Grid");
  await gotoAppPath(page, "/");
  await expect(page.getByRole("navigation", { name: "Primary navigation" })).toBeVisible();
});

test.afterEach(async ({ page }) => {
  if (seeded) await restoreSpendingSettings(page, seeded.previous);
  seeded = undefined;
});

for (const direction of ["ltr", "rtl"] as const) {
  test(`contextual creation menu and direct Spending entries at 320px ${direction}`, async ({
    page,
  }) => {
    const { bank, card } = seeded!;
    await page.setViewportSize({ width: 320, height: 844 });
    await gotoAppPath(page, `/cashflow?dir=${direction}`);
    const add = page
      .getByRole("main")
      .getByRole("button", { name: "More options", exact: true })
      .first();
    await expect(add).toBeInViewport();
    const bounds = await tapArea(add);
    expect(bounds.width).toBeGreaterThanOrEqual(44);
    expect(bounds.height).toBeGreaterThanOrEqual(44);
    await add.click();
    await page.getByRole("button", { name: "Add expense", exact: true }).click();
    let dialog = page.getByRole("dialog");
    await expect(dialog.getByRole("heading", { name: "Add expense" })).toBeVisible();
    await expect(dialog.getByRole("radiogroup")).toHaveCount(0);
    await expect(dialog.getByRole("button", { name: "Next", exact: true })).toHaveCount(0);
    const account = dialog.getByRole("combobox", { name: "Account", exact: true });
    await expect(account).toContainText("Select an account");
    const amount = dialog.getByRole("textbox", { name: "Amount", exact: true });
    expect((await amount.boundingBox())!.y).toBeLessThan((await account.boundingBox())!.y);
    // Enabled from the start: a missing account is reported on its row instead.
    const save = dialog.getByRole("button", { name: "Add expense", exact: true });
    await expect(save).toBeEnabled();
    await account.click();
    await page.getByRole("option", { name: card.name }).click();
    await amount.fill("12.50");
    const created = page.waitForResponse(
      (response) =>
        response.request().method() === "POST" &&
        /\/api\/v1\/activities$/.test(new URL(response.url()).pathname),
    );
    await save.click();
    const response = await created;
    expect(response.ok()).toBe(true);
    expect(response.request().postDataJSON()).toMatchObject({
      activityType: "WITHDRAWAL",
      amount: 12.5,
    });
    await expect(page).not.toHaveURL(/transactions\/new/);

    await add.click();
    await page.getByRole("button", { name: "Add income", exact: true }).click();
    dialog = page.getByRole("dialog");
    await expect(dialog.getByRole("heading", { name: "Add income" })).toBeVisible();
    await expect(dialog.getByRole("combobox", { name: "Account", exact: true })).toContainText(
      bank.name,
    );
    await dialog.getByRole("combobox", { name: "Account", exact: true }).click();
    await expect(page.getByRole("option", { name: card.name })).toHaveCount(0);
    await page.getByRole("option", { name: bank.name }).click();
    await dialog.getByRole("button", { name: "Close", exact: true }).click();
    await expect(page).not.toHaveURL(/transactions\/new/);

    await add.click();
    await page.getByRole("button", { name: "Transfer", exact: true }).click();
    dialog = page.getByRole("dialog");
    await expect(dialog).toBeVisible();
    await expect(dialog.getByRole("radiogroup")).toHaveCount(0);
    await expect(dialog.getByRole("button", { name: "Next", exact: true })).toHaveCount(0);
    await dialog.getByRole("button", { name: "Close", exact: true }).click();

    await page.getByRole("link", { name: "Search", exact: true }).click();
    const search = page.getByRole("dialog");
    await search.getByRole("combobox").fill("expense");
    await search.getByRole("option", { name: "Add expense", exact: true }).click();
    await expect(
      page.getByRole("dialog").getByRole("heading", { name: "Add expense" }),
    ).toBeVisible();
    expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(
      true,
    );
  });
}

test("the compact dashboard title shares a row with square actions", async ({ page }) => {
  for (const direction of ["ltr", "rtl"]) {
    for (const width of [320, 402]) {
      await page.setViewportSize({ width, height: 874 });
      await gotoAppPath(page, `/dashboard?dir=${direction}`);
      const title = page.getByRole("main").getByText("Investments", { exact: true }).first();
      await expect(title).toBeVisible();
      const filter = page.getByRole("combobox", {
        name: "Choose portfolio: All Accounts",
        exact: true,
      });
      const menu = page
        .getByRole("main")
        .getByRole("button", { name: "More options", exact: true })
        .first();
      for (const action of [filter, menu]) {
        await expect(action).toBeInViewport({ ratio: 1 });
        const box = (await action.boundingBox())!;
        const tab = (await title.boundingBox())!;
        expect(Math.abs(box.width - box.height)).toBeLessThanOrEqual(1);
        expect((await tapArea(action)).width).toBeGreaterThanOrEqual(44);
        expect(Math.abs(box.y + box.height / 2 - (tab.y + tab.height / 2))).toBeLessThan(2);
      }
      if (width === 402 && direction === "ltr") {
        await page.screenshot({ path: test.info().outputPath("restored-dashboard-header.png") });
      }
      await expect
        .poll(() => page.evaluate(() => document.documentElement.scrollWidth <= innerWidth))
        .toBe(true);
    }
  }
});

test("all dashboards use the overflow menu for creation without a separate plus button", async ({
  page,
}) => {
  await gotoAppPath(page, "/dashboard");
  await expect(page.getByRole("button", { name: "Add", exact: true })).toHaveCount(0);
  await page
    .getByRole("main")
    .getByRole("button", { name: "More options", exact: true })
    .first()
    .click();
  await expect(page.getByRole("button", { name: "Add transaction", exact: true })).toBeVisible();
  await expect(page.getByRole("button", { name: "Add expense", exact: true })).toBeVisible();
  await expect(page.getByRole("button", { name: "Add income", exact: true })).toBeVisible();
  await expect(page.getByRole("button", { name: "Update prices", exact: true })).toBeVisible();
  await page.keyboard.press("Escape");
  await gotoAppPath(page, "/net-worth");
  await expect(page.getByRole("button", { name: "Add", exact: true })).toHaveCount(0);
  await page
    .getByRole("main")
    .getByRole("button", { name: "More options", exact: true })
    .first()
    .click();
  await expect(page.getByRole("button", { name: "Add expense", exact: true })).toBeVisible();
  await expect(page.getByRole("button", { name: "Add income", exact: true })).toBeVisible();
  await page.getByRole("button", { name: "Add Asset", exact: true }).click();
  await expect(
    page.getByRole("dialog").getByRole("heading", { name: "Add New Asset", exact: true }),
  ).toBeVisible();
});
