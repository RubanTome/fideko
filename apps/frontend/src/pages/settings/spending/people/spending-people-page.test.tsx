import userEvent from "@testing-library/user-event";
import { MemoryRouter } from "react-router-dom";
import { beforeEach, expect, it, vi } from "vitest";

import { render, screen } from "@/test/render";

import SpendingPeoplePage from "./spending-people-page";

const mocks = vi.hoisted(() => ({
  create: { mutate: vi.fn(), isPending: false },
  update: { mutate: vi.fn(), isPending: false },
  remove: { mutate: vi.fn(), isPending: false },
}));
vi.mock("@/features/spending/hooks/use-people", () => {
  const people = [
    { id: "old", name: "Old", isArchived: true },
    { id: "ana", name: "Ana", isArchived: false },
  ];
  return {
    usePeople: () => ({ people, isLoading: false, isError: false }),
    usePeopleMutations: () => mocks,
  };
});
vi.mock("@/features/spending/hooks/use-spending-settings", () => ({
  useSpendingSettings: () => ({ isEnabled: true, isLoading: false }),
}));

beforeEach(() => {
  vi.clearAllMocks();
  render(
    <MemoryRouter>
      <SpendingPeoplePage />
    </MemoryRouter>,
  );
});

it("refuses a name in use but takes an archived one back", async () => {
  const user = userEvent.setup();
  await user.click(screen.getByRole("button", { name: "Add a person" }));
  const name = screen.getByRole("textbox", { name: "Name" });

  await user.type(name, "ana");
  expect(screen.getByText("There is already a person with this name.")).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Add" })).toBeDisabled();

  await user.clear(name);
  await user.type(name, " Old {Enter}");
  expect(mocks.create.mutate).toHaveBeenCalledWith("Old", expect.anything());
});

it("asks before removing, and restores an archived person", async () => {
  const user = userEvent.setup();
  await user.click(screen.getByRole("button", { name: "Remove Ana" }));
  expect(mocks.remove.mutate).not.toHaveBeenCalled();
  await user.click(screen.getByRole("button", { name: "Remove" }));
  expect(mocks.remove.mutate).toHaveBeenCalledWith("ana");

  await user.click(await screen.findByRole("button", { name: "Restore Old" }));
  expect(mocks.update.mutate).toHaveBeenCalledWith({ id: "old", patch: { isArchived: false } });
});
