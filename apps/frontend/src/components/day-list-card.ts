interface ListItem {
  kind: "header" | "row";
}

/**
 * Classes that join the cards between two day headings into one, with a hairline
 * between rows. The virtualizer positions each row on its own, so the rows cannot
 * share a parent card: each one drops the corners and edge it shares instead.
 */
export function joinedDayCardClass(items: readonly ListItem[], index: number): string {
  const joinsPrevious = items[index - 1]?.kind === "row";
  const joinsNext = items[index + 1]?.kind === "row";
  return [
    joinsPrevious && "rounded-t-none border-t-0",
    joinsNext && "rounded-b-none border-b-border",
    // Each row's own shadow would fall on the row below it.
    (joinsPrevious || joinsNext) && "shadow-none",
  ]
    .filter(Boolean)
    .join(" ");
}
