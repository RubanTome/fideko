// Accent colour (My account and Settings → Appearance), set on <html> as
// data-accent; accent-colors.css overrides the theme's accent for each option.
export const accentColorOptions = [
  "theme",
  "blue",
  "indigo",
  "violet",
  "pink",
  "orange",
  "teal",
  "graphite",
] as const;

export type AccentColor = (typeof accentColorOptions)[number];

export function isAccentColor(value: unknown): value is AccentColor {
  return accentColorOptions.some((option) => option === value);
}

/** The saved option, or the theme's own accent when missing or unknown to this version. */
export function resolveAccentColor(value: unknown): AccentColor {
  return isAccentColor(value) ? value : "theme";
}
