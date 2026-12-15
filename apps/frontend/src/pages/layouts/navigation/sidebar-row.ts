// One row of the desktop sidebar, as macOS draws it: a compact, softly rounded row
// whose selection is a tint of the accent rather than a raised button.
export const rowClass =
  "text-foreground flex h-9 w-full items-center gap-3 rounded-[0.625rem] px-2.5 text-sm transition-colors duration-200 motion-reduce:transition-none hover:bg-foreground/[0.06] focus-visible:ring-ring focus-visible:ring-2 focus-visible:outline-none [&_svg]:size-[1.125rem]!";

export const activeRowClass =
  "bg-primary/15 hover:bg-primary/20 font-semibold [&_svg]:text-primary";
