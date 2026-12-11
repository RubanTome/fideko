# Brand assets

This directory holds the Fideko logo and icons.

## The mark

A struck coin (milled edge, double rim) holding an "F" drawn as three parallel
strands. "Fideko" echoes _fideo_, Spanish for a thin noodle: the strands are
noodles, the coin is the wealth they carry. The middle bar of the "F" is three
short wavy strands. Gold (`#fbeec8` → `#e6c983` → `#b98d45`) on a deep warm
brown (`#4a4230` → `#25211a`).

## Sources

The SVG files are the masters; every PNG, ICO and ICNS is rendered from them.

| File                                     | Use                                                        |
| ---------------------------------------- | ---------------------------------------------------------- |
| `fideko-mark.svg`                        | Gold mark on transparent (startup screen, `logo-gold.png`) |
| `fideko-mark-white.svg`                  | White silhouette (macOS Icon Composer layer)               |
| `fideko-round.svg`                       | Mark on a dark disc (sidebar, login, onboarding, favicon)  |
| `fideko-app-icon.svg`                    | Desktop app icon, source of `app-icon.png`                 |
| `fideko-square.svg`                      | Full-bleed square (PWA maskable icon, Apple touch icon)    |
| `fideko-splash.svg`                      | Light splash image with the wordmark                       |
| `android-fg.svg`, `-bg.svg`, `-mono.svg` | Android adaptive icon layers                               |

To regenerate the Tauri icons after changing the app icon, render
`fideko-app-icon.svg` to `app-icon.png` (1024 × 1024), then run
`pnpm tauri icon app-icon.png -o icons` from `apps/tauri`. That command also
rewrites the Android adaptive icon foreground and its XML: restore the XML and
the layers rendered from the `android-*.svg` files afterwards.

## Attribution

Fideko is based on [Wealthfolio](https://wealthfolio.app/). It is not affiliated
with or endorsed by the Wealthfolio project. Wealthfolio and the Wealthfolio
logo are trademarks of Teymz Inc.; see [TRADEMARKS.md](../../TRADEMARKS.md).
