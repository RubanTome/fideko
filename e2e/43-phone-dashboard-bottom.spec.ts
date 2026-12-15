import { expect, test, type Page } from "./fixtures";
import { BASE_URL, completeOnboardingIfNeeded, gotoAppPath } from "./helpers";

const api = `${BASE_URL}/api/v1`;

async function seedCashAccount(page: Page) {
  const account = await page.request.post(`${api}/accounts`, {
    data: {
      name: `Dashboard bottom ${Date.now().toString(36)}`,
      accountType: "CASH",
      currency: "USD",
      isDefault: false,
      isActive: true,
      trackingMode: "TRANSACTIONS",
    },
  });
  expect(account.ok(), await account.text()).toBeTruthy();
  const { id } = (await account.json()) as { id: string };
  const deposit = await page.request.post(`${api}/activities`, {
    data: {
      accountId: id,
      activityType: "DEPOSIT",
      activityDate: "2024-01-02T15:00:00Z",
      amount: 1000,
      currency: "USD",
      fee: 0,
      needsReview: false,
    },
  });
  expect(deposit.ok(), await deposit.text()).toBeTruthy();
  return id;
}

// Scrolls the visible dashboard tab to its end and measures its last card.
async function measureBottom(page: Page) {
  return page.evaluate(async () => {
    const pane = [...document.querySelectorAll<HTMLElement>("[data-virtual-scroll-parent]")].find(
      (element) => {
        const box = element.getBoundingClientRect();
        return (
          box.width > 0 && Math.abs(box.left) < 1 && element.querySelector('[data-slot="card"]')
        );
      },
    );
    if (!pane) return null;
    pane.scrollTop = pane.scrollHeight;
    await new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve)));
    const nav = document.querySelector('nav[aria-label="Primary navigation"]')!;
    const cardBottoms = [...pane.querySelectorAll('[data-slot="card"]')].map(
      (card) => card.getBoundingClientRect().bottom,
    );
    return {
      scrolls: pane.scrollHeight > pane.clientHeight,
      lastCardBottom: Math.max(...cardBottoms),
      navTop: nav.getBoundingClientRect().top,
    };
  });
}

test("phone dashboard tabs end above the navigation bar", async ({ page }) => {
  test.setTimeout(120_000);
  await completeOnboardingIfNeeded(page);
  const accountId = await seedCashAccount(page);
  // Other specs' accounts share this worker's database, so the short-content case
  // shows a portfolio holding only this account. Their data can only lengthen the
  // all-accounts view, which must scroll. Net Worth has no portfolio scope, so its
  // short case still assumes the worker's accounts fit in 4000px.
  const portfolio = await page.request.post(`${api}/portfolios`, {
    data: { name: `Dashboard bottom ${Date.now().toString(36)}`, accountIds: [accountId] },
  });
  expect(portfolio.ok(), await portfolio.text()).toBeTruthy();
  const { id: portfolioId } = (await portfolio.json()) as { id: string };
  const state = await (
    await page.request.post(`${api}/profiles/get_profile_state`, { data: {} })
  ).json();
  const portfolioKey = `profile:${state.session?.profileId ?? state.profiles[0].id}:dashboard-portfolio-id`;

  try {
    for (const tab of ["investments", "net-worth"]) {
      for (const { viewport, scrolls } of [
        // Content longer than the screen scrolls clear of the bar.
        { viewport: { width: 375, height: 667 }, scrolls: true },
        // Content shorter than the screen does not scroll.
        { viewport: { width: 393, height: 4000 }, scrolls: false },
      ]) {
        await page.setViewportSize(viewport);
        await gotoAppPath(page, `/dashboard?tab=${tab}`);
        if (tab === "investments" && !scrolls) {
          await page.evaluate(({ key, id }) => localStorage.setItem(key, JSON.stringify(id)), {
            key: portfolioKey,
            id: portfolioId,
          });
          await page.reload();
        }
        await expect(async () => {
          const layout = await measureBottom(page);
          expect(layout, `${tab} cards not found`).not.toBeNull();
          expect(layout!.scrolls).toBe(scrolls);
          // The nav bar floats over the content: the last card must end above it.
          expect(layout!.lastCardBottom).toBeLessThanOrEqual(layout!.navTop + 1);
        }, `${tab} at ${viewport.width}×${viewport.height}`).toPass({ timeout: 30_000 });
      }
    }
  } finally {
    // Spec 29 expects only its own portfolios.
    const removed = await page.request.delete(`${api}/portfolios/${portfolioId}`);
    expect(removed.ok(), await removed.text()).toBeTruthy();
  }
});
