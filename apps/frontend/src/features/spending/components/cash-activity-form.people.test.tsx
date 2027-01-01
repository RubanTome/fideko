import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import userEvent from "@testing-library/user-event";
import type { ReactNode } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { updateActivity } from "@/adapters";
import { setActivityDocuments } from "@/features/documents/adapters/documents";
import type { Activity } from "@/lib/types";
import { render, screen, waitFor } from "@/test/render";

import { setActivityPeople } from "../adapters/cash-activities";
import { createPerson } from "../adapters/people";
import type { Person } from "../types/person";
import { CashActivityForm } from "./cash-activity-form";

globalThis.ResizeObserver ??= class {
  observe() {}
  unobserve() {}
  disconnect() {}
} as typeof ResizeObserver;
HTMLElement.prototype.scrollIntoView ??= () => undefined;

const store = vi.hoisted(() => ({ people: [] as Person[] }));

vi.mock("@/adapters", () => ({
  createActivity: vi.fn(),
  findTransferMatchCandidates: vi.fn(() => Promise.resolve([])),
  updateActivity: vi.fn((payload: unknown) => Promise.resolve(payload)),
  logger: { error: vi.fn(), warn: vi.fn(), info: vi.fn(), debug: vi.fn() },
}));
vi.mock("../adapters/cash-activities", () => ({
  assignActivityCategory: vi.fn(),
  setActivityEvent: vi.fn(),
  setActivityPeople: vi.fn(() => Promise.resolve()),
  unassignActivityCategory: vi.fn(),
}));
vi.mock("@/features/documents/adapters/documents", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  listDocuments: () =>
    Promise.resolve([
      { id: "ticket", kind: "receipt", name: "Ticket", activity: { id: "lunch", currency: "CHF" } },
      { id: "lease", kind: "contract", name: "Lease", activity: null },
    ]),
  setActivityDocuments: vi.fn(() => Promise.resolve()),
}));
vi.mock("../adapters/people", () => ({
  listPeople: vi.fn(() => Promise.resolve([...store.people])),
  createPerson: vi.fn(({ name }: { name: string }) => {
    const created = person(name.toLowerCase(), name);
    store.people.push(created);
    return Promise.resolve(created);
  }),
}));
vi.mock("@/hooks/use-accounts", () => {
  const accounts = [
    { id: "bank", name: "Bank", currency: "CHF", accountType: "CASH", isActive: true },
  ];
  return { useAccounts: () => ({ accounts }) };
});
vi.mock("@/hooks/use-settings", () => {
  const data = { baseCurrency: "CHF" };
  return { useSettings: () => ({ data }) };
});
vi.mock("@/hooks/use-platform", () => ({
  useIsMobileViewport: () => false,
  usePlatform: () => ({ isIOS: false }),
}));
vi.mock("@/hooks/use-taxonomies", () => {
  const result = { data: null };
  return { useTaxonomy: () => result };
});
vi.mock("../hooks/use-spending-settings", () => {
  const settings = { accountIds: ["bank"] };
  return { useSpendingSettings: () => ({ settings }) };
});
vi.mock("../hooks/use-spending-events", () => {
  const empty = { data: [] };
  return { useSpendingEvents: () => empty, useEventTypes: () => empty };
});
vi.mock("./activity-split-review-provider", () => ({
  isActivityEditCancelled: () => false,
  useActivitySplitReview: () => (updates: unknown[]) => Promise.resolve(updates),
}));
vi.mock("./event-dialog-provider", () => ({
  useEventDialog: () => ({ openEventDialog: vi.fn(), openEventTypeDialog: vi.fn() }),
}));

function person(id: string, name: string, isArchived = false): Person {
  return { id, name, color: null, isArchived, createdAt: "", updatedAt: "" };
}

function renderForm(activity: Partial<Activity> = {}) {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const wrapper = ({ children }: { children: ReactNode }) => (
    <QueryClientProvider client={client}>{children}</QueryClientProvider>
  );
  const entry = {
    id: "lunch",
    accountId: "bank",
    activityType: "WITHDRAWAL",
    activityDate: "2026-07-13T12:00:00.000Z",
    amount: "100",
    currency: "CHF",
    notes: "Lunch",
    ...activity,
  } as unknown as Activity;
  return render(<CashActivityForm open onOpenChange={vi.fn()} activity={entry} />, { wrapper });
}

describe("CashActivityForm people", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    store.people = [person("ana", "Ana"), person("rui", "Rui"), person("old", "Old", true)];
  });

  it("saves several people, one of them added on the spot", async () => {
    const user = userEvent.setup();
    renderForm();

    await user.click(screen.getByRole("button", { name: "For whom" }));
    await user.click(await screen.findByRole("option", { name: "Ana" }));
    expect(screen.queryByRole("option", { name: "Old" })).not.toBeInTheDocument();
    await user.type(screen.getByPlaceholderText("Search or add a person"), "Zoe");
    await user.click(screen.getByRole("option", { name: "Add Zoe" }));
    expect(await screen.findByText("Ana, Zoe")).toBeInTheDocument();
    expect(screen.getByText("The amount is shared equally between them.")).toBeInTheDocument();
    expect(createPerson).toHaveBeenCalledWith(expect.objectContaining({ name: "Zoe" }));

    await user.keyboard("{Escape}");
    await user.click(screen.getByRole("button", { name: "Update" }));
    await waitFor(() => expect(setActivityPeople).toHaveBeenCalledWith("lunch", ["ana", "zoe"]));
  });

  it("shows an archived person already on the entry and leaves the people alone", async () => {
    const user = userEvent.setup();
    renderForm({ personIds: ["old"] });

    expect(await screen.findByText("Old")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Update" }));
    await waitFor(() => expect(updateActivity).toHaveBeenCalled());
    expect(setActivityPeople).not.toHaveBeenCalled();
  });
});

describe("CashActivityForm documents", () => {
  beforeEach(() => vi.clearAllMocks());

  it("shows the documents of the entry and saves one being detached", async () => {
    const user = userEvent.setup();
    renderForm();

    expect(await screen.findByRole("button", { name: "Ticket" })).toBeInTheDocument();
    expect(screen.queryByText("Lease")).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Detach Ticket" }));
    await user.click(screen.getByRole("button", { name: "Update" }));
    await waitFor(() => expect(setActivityDocuments).toHaveBeenCalledWith("lunch", []));
  });

  it("leaves the documents alone when they were not changed", async () => {
    const user = userEvent.setup();
    renderForm();

    await screen.findByRole("button", { name: "Ticket" });
    await user.click(screen.getByRole("button", { name: "Update" }));
    await waitFor(() => expect(updateActivity).toHaveBeenCalled());
    expect(setActivityDocuments).not.toHaveBeenCalled();
  });
});
