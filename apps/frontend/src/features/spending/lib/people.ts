import type { Person } from "../types/person";

const PERSON_COLORS = [
  "#3b82f6",
  "#f97316",
  "#22c55e",
  "#8b5cf6",
  "#ec4899",
  "#14b8a6",
  "#eab308",
  "#ef4444",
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
