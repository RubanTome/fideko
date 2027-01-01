import { fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import { AddEntryMenu } from "./add-entry-menu";

const navigate = vi.hoisted(() => vi.fn());
const add = vi.hoisted(() => vi.fn());
vi.mock("@/features/documents/hooks/use-documents", () => ({
  useDocumentMutations: () => ({ add: { mutate: add, isPending: false } }),
}));
vi.mock("@/hooks", () => ({ useHapticFeedback: () => ({ triggerHaptic: vi.fn() }) }));
vi.mock("react-router-dom", () => ({
  useNavigate: () => navigate,
  useLocation: () => ({ pathname: "/cashflow", search: "", key: "origin" }),
}));

beforeEach(() => vi.clearAllMocks());

it.each([
  ["Add expense", "?type=WITHDRAWAL"],
  ["Add income", "?type=DEPOSIT"],
  ["Transfer", "?type=TRANSFER"],
  ["Add transaction", ""],
])("opens the form of %s over the spending page", async (label, query) => {
  render(<AddEntryMenu />);
  fireEvent.click(screen.getByRole("button", { name: "Add" }));
  fireEvent.click(await screen.findByRole("button", { name: label }));
  expect(navigate).toHaveBeenLastCalledWith(`/spending/transactions/new${query}`, {
    replace: false,
    state: { backgroundLocation: expect.objectContaining({ pathname: "/cashflow" }) },
  });
});

it("stores the photo of a receipt, then opens an expense with it attached", () => {
  add.mockImplementation((_input, { onSuccess }) => onSuccess({ id: "receipt-1" }));
  render(<AddEntryMenu />);
  const input = screen.getByLabelText("Scan a receipt");
  expect(input).toHaveAttribute("capture", "environment");

  const file = new File(["photo"], "IMG_0001.jpg", { type: "image/jpeg" });
  fireEvent.change(input, { target: { files: [file] } });

  expect(add).toHaveBeenCalledWith({ file, kind: "receipt" }, expect.anything());
  expect(navigate).toHaveBeenLastCalledWith(
    "/spending/transactions/new?type=WITHDRAWAL&document=receipt-1",
    expect.anything(),
  );
});
