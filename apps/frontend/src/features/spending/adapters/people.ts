import { invoke, logger } from "#platform";
import type { NewPerson, Person, UpdatePerson } from "../types/person";

export const listPeople = async (): Promise<Person[]> => {
  try {
    return await invoke<Person[]>("list_people");
  } catch (e) {
    logger.error("Error listing people.");
    throw e;
  }
};

export const createPerson = async (person: NewPerson): Promise<Person> => {
  try {
    return await invoke<Person>("create_person", { person });
  } catch (e) {
    logger.error("Error creating person.");
    throw e;
  }
};

export const updatePerson = async (id: string, patch: UpdatePerson): Promise<Person> => {
  try {
    return await invoke<Person>("update_person", { id, patch });
  } catch (e) {
    logger.error("Error updating person.");
    throw e;
  }
};

/** Deletes a person no entry uses; archives the others. */
export const removePerson = async (id: string): Promise<void> => {
  try {
    await invoke<void>("remove_person", { id });
  } catch (e) {
    logger.error("Error removing person.");
    throw e;
  }
};
