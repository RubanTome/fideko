// @vitest-environment node
import { readFileSync } from "node:fs";
import { expect, it } from "vitest";
import { accentColorOptions, resolveAccentColor } from "./accent-colors";

const css = readFileSync(new URL("./accent-colors.css", import.meta.url), "utf8");

function luminance(hex: string) {
  const [r, g, b] = [1, 3, 5].map((at) => {
    const channel = parseInt(hex.slice(at, at + 2), 16) / 255;
    return channel <= 0.04045 ? channel / 12.92 : ((channel + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

function contrast(a: string, b: string) {
  const [high, low] = [luminance(a), luminance(b)].sort((x, y) => y - x);
  return (high + 0.05) / (low + 0.05);
}

it.each(accentColorOptions.filter((option) => option !== "theme"))(
  "%s stays readable in light and dark mode",
  (option) => {
    const tint = (selector: string) =>
      /--accent-tint: (#\w{6})/.exec(
        css.split(`${selector}[data-accent="${option}"]`)[1] ?? "",
      )?.[1];
    const light = tint("\n:root") ?? "";
    const dark = tint("\n:root.dark") ?? "";
    for (const surface of ["#ffffff", "#f2f2f4"])
      expect(contrast(light, surface)).toBeGreaterThanOrEqual(4.5);
    for (const surface of ["#09090b", "#161618", "#121214"])
      expect(contrast(dark, surface)).toBeGreaterThanOrEqual(4.5);
  },
);

it("falls back to the theme's accent for a name it doesn't know", () => {
  expect(resolveAccentColor("ultraviolet")).toBe("theme");
  expect(resolveAccentColor(undefined)).toBe("theme");
});
