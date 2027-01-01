import userEvent from "@testing-library/user-event";
import { MemoryRouter } from "react-router-dom";
import { beforeEach, expect, it, vi } from "vitest";

import { PrivacyProvider } from "@/context/privacy-context";
import { render, screen } from "@/test/render";

import type { PersonBreakdownRow } from "../types/report";
import { ByPersonCard } from "./by-person-card";

const mocks = vi.hoisted(() => ({ people: [] as { id: string; name: string }[] }));
vi.mock("../hooks/use-people", () => ({ usePeople: () => ({ people: mocks.people }) }));
vi.mock("@/hooks/use-taxonomies", () => {
  const data = {
    categories: [{ id: "leisure", taxonomyId: "spending_categories", name: "Leisure" }],
  };
  return { useTaxonomy: () => ({ data }) };
});

const BREAKDOWN: PersonBreakdownRow[] = [
  { personId: "ana", taxonomyId: "spending_categories", categoryId: "leisure", amount: 75 },
  { personId: null, taxonomyId: "spending_categories", categoryId: "leisure", amount: 25 },
];

const setup = () =>
  render(
    <MemoryRouter>
      <PrivacyProvider>
        <ByPersonCard breakdown={BREAKDOWN} currency="CHF" startDate="2026-01-01" />
      </PrivacyProvider>
    </MemoryRouter>,
  );

beforeEach(() => {
  mocks.people = [{ id: "ana", name: "Ana" }];
});

it("unfolds a person to categories that open their entries", async () => {
  setup();
  expect(screen.getByRole("button", { name: /No one in particular/ })).toBeInTheDocument();

  await userEvent.click(screen.getByRole("button", { name: /Ana.*75%/ }));

  expect(screen.getByRole("link", { name: /Leisure/ })).toHaveAttribute(
    "href",
    "/activities?tab=spending&category=leisure&people=ana&from=2026-01-01",
  );
});

it("shows income apart from spending", async () => {
  setup();
  await userEvent.click(screen.getByRole("button", { name: "Income" }));
  expect(screen.getByText("Nothing in this period.")).toBeInTheDocument();
});

it("stays away until someone has been added", () => {
  mocks.people = [];
  setup();
  expect(screen.queryByText("By person")).not.toBeInTheDocument();
});
