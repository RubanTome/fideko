import { fireEvent, render, screen } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import { AddEntryMenu } from "./add-entry-menu";

const navigate = vi.hoisted(() => vi.fn());
vi.mock("@/hooks", () => ({ useHapticFeedback: () => ({ triggerHaptic: vi.fn() }) }));
vi.mock("react-router-dom", () => ({
  useNavigate: () => navigate,
  useLocation: () => ({ pathname: "/cashflow", search: "", key: "origin" }),
}));

it.each([
  ["Add expense", "WITHDRAWAL"],
  ["Add income", "DEPOSIT"],
  ["Transfer", "TRANSFER"],
])("opens the form of %s over the spending page", async (label, type) => {
  render(<AddEntryMenu />);
  fireEvent.click(screen.getByRole("button", { name: "Add" }));
  fireEvent.click(await screen.findByRole("button", { name: label }));
  expect(navigate).toHaveBeenLastCalledWith(`/spending/transactions/new?type=${type}`, {
    replace: false,
    state: { backgroundLocation: expect.objectContaining({ pathname: "/cashflow" }) },
  });
});
