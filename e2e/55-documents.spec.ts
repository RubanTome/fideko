import { createAccount, restoreSpendingSettings, uniqueName, useSpendingAccounts } from "./api";
import { expect, test } from "./fixtures";
import { completeOnboardingIfNeeded, gotoAppPath } from "./helpers";

const PHOTO = {
  name: "IMG_0001.png",
  mimeType: "image/png",
  buffer: Buffer.from(
    "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==",
    "base64",
  ),
};
const CONTRACT = {
  name: "Phone contract.pdf",
  mimeType: "application/pdf",
  buffer: Buffer.from("%PDF-1.4\n%%EOF"),
};

test("a scanned receipt is kept in the documents with its expense", async ({ page }) => {
  await completeOnboardingIfNeeded(page);
  const account = await createAccount(page, {
    name: uniqueName("Receipts"),
    accountType: "CASH",
    currency: "CAD",
  });
  const previousSpending = await useSpendingAccounts(page, [account.id]);
  const payee = uniqueName("Bakery");
  try {
    await gotoAppPath(page, "/cashflow");
    await page.getByRole("button", { name: "Add", exact: true }).click();
    const chooser = page.waitForEvent("filechooser");
    await page.getByRole("button", { name: "Scan a receipt" }).click();
    await (await chooser).setFiles(PHOTO);

    // The expense opens with the receipt, which can be looked at while it is filled in.
    await expect(page.getByRole("heading", { name: "Add expense" })).toBeVisible();
    await page.getByRole("button", { name: "Receipt", exact: true }).click();
    await expect(page.getByRole("img", { name: "Receipt" })).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(page.getByRole("heading", { name: "Document", exact: true })).toBeHidden();

    await page.getByLabel("Amount").fill("7.20");
    await page.getByLabel("Notes / Payee").fill(payee);
    await page.screenshot({ path: test.info().outputPath("expense.png") });
    await page.getByRole("button", { name: "Create" }).click();
    await expect(page.getByRole("heading", { name: "Add expense" })).toBeHidden();

    await gotoAppPath(page, "/documents");
    const main = page.getByRole("main");
    const receipt = main.getByRole("button", { name: new RegExp(payee) });
    await expect(receipt).toContainText("7.20");

    const library = page.waitForEvent("filechooser");
    await main.getByRole("button", { name: "Add", exact: true }).click();
    await (await library).setFiles(CONTRACT);
    await expect(page.getByLabel("Name")).toHaveValue("Phone contract");
    await page.getByRole("combobox", { name: "Folder" }).click();
    await page.getByRole("option", { name: "Contracts" }).click();
    await page.getByRole("button", { name: "Save" }).click();

    await main.getByRole("button", { name: /^Contracts/ }).click();
    await expect(receipt).toBeHidden();
    await main.getByRole("button", { name: /^Phone contract/ }).click();
    const download = page.waitForEvent("download");
    await page.getByRole("button", { name: "Download" }).click();
    expect((await download).suggestedFilename()).toBe("Phone contract.pdf");

    await page.getByRole("button", { name: "Delete" }).click();
    await page.getByRole("alertdialog").getByRole("button", { name: "Delete" }).click();
    await expect(main.getByRole("button", { name: /^Phone contract/ })).toBeHidden();
    await expect(receipt).toBeVisible();
    await page.screenshot({ path: test.info().outputPath("documents.png") });
    await page.setViewportSize({ width: 390, height: 844 });
    await page.screenshot({ path: test.info().outputPath("documents-phone.png") });
    await expect
      .poll(() => page.evaluate(() => document.documentElement.scrollWidth <= innerWidth))
      .toBe(true);
  } finally {
    await restoreSpendingSettings(page, previousSpending);
  }
});
