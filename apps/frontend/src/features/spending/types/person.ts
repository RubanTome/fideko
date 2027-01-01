/** A household member entries can be tagged with. A label, not a user account. */
export interface Person {
  id: string;
  name: string;
  color?: string | null;
  /** Kept for past entries, no longer offered for new ones. */
  isArchived: boolean;
  createdAt: string;
  updatedAt: string;
}

export interface NewPerson {
  name: string;
  color?: string | null;
}

/** Omitted fields stay unchanged. */
export interface UpdatePerson {
  name?: string;
  color?: string;
  isArchived?: boolean;
}
