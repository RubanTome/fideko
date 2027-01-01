import { fireEvent, render, screen } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import type { FinanceDocument } from "../types";
import DocumentsPage from "./documents-page";

const base = { contentType: "image/jpeg", size: 1000, documentDate: "2026-05-04" };
const DOCUMENTS: FinanceDocument[] = [
  {
    ...base,
    id: "1",
    kind: "receipt",
    name: "Receipt",
    activity: { id: "a", amount: "-45.20", currency: "CHF", notes: "Corner shop" },
  },
  { ...base, id: "2", kind: "contract", name: "Lease" },
];

vi.mock("@/pages/layouts/mobile-stack/use-mobile-stack", () => ({
  useBackNavigation: () => vi.fn(),
}));
vi.mock("../hooks/use-documents", () => ({
  useDocuments: () => ({ documents: DOCUMENTS, isLoading: false, isError: false }),
  useDocumentMutations: () => ({ add: { mutate: vi.fn(), isPending: false } }),
}));

it("filters by folder, and finds a receipt by the payee of its expense", () => {
  render(<DocumentsPage />);
  expect(screen.getByText("Receipt")).toBeInTheDocument();
  expect(screen.getByText("Lease")).toBeInTheDocument();

  fireEvent.click(screen.getByRole("button", { name: /^Contracts/ }));
  expect(screen.queryByText("Receipt")).not.toBeInTheDocument();
  expect(screen.getByText("Lease")).toBeInTheDocument();

  fireEvent.click(screen.getByRole("button", { name: /^All/ }));
  fireEvent.change(screen.getByRole("searchbox"), { target: { value: "corner" } });
  expect(screen.getByText("Receipt")).toBeInTheDocument();
  expect(screen.queryByText("Lease")).not.toBeInTheDocument();
});
