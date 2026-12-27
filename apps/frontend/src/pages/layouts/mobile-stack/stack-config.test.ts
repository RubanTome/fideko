import { describe, expect, it } from "vitest";
import { stackTabsFor } from "./stack-config";

describe("stacked tabs from the navigation", () => {
  it("makes a tab of each destination, with / as the overview's first screen", () => {
    expect(stackTabsFor(["/overview", "/holdings"])).toEqual([
      { id: "overview", rootPath: "/overview", aliases: ["/"] },
      { id: "holdings", rootPath: "/holdings" },
    ]);
  });

  it("leaves the assistant out: its tool cards don't survive a hidden screen", () => {
    expect(stackTabsFor(["/dashboard", "/assistant"]).map((tab) => tab.id)).toEqual(["dashboard"]);
  });
});
