import type { Person } from "../types/person";

// Theme colours, so the dots follow the chosen theme.
const PERSON_COLORS = [
  "var(--chart-1)",
  "var(--chart-2)",
  "var(--chart-3)",
  "var(--chart-4)",
  "var(--chart-5)",
  "var(--chart-6)",
  "var(--chart-7)",
  "var(--chart-8)",
];

/** The first palette colour nobody has yet, so people stay easy to tell apart. */
export function nextPersonColor(people: readonly Person[]): string {
  const used = new Set(people.map((person) => person.color));
  return (
    PERSON_COLORS.find((color) => !used.has(color)) ??
    PERSON_COLORS[people.length % PERSON_COLORS.length]
  );
}

/** Names are unique whatever their case, as on the server. */
export function findPersonByName(people: readonly Person[], name: string): Person | undefined {
  const wanted = name.trim().toLowerCase();
  return people.find((person) => person.name.toLowerCase() === wanted);
}

/** The people of an entry, in the order of the list; unknown ids are left out. */
export function peopleOf(people: readonly Person[], ids: readonly string[] | undefined): Person[] {
  return ids?.length ? people.filter((person) => ids.includes(person.id)) : [];
}

export function samePeople(a: readonly string[], b: readonly string[]): boolean {
  return a.length === b.length && a.every((id) => b.includes(id));
}
