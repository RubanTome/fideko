-- People an expense or an income is for. Labels inside one private account:
-- never users, never shared.

CREATE TABLE spending_people (
    id TEXT NOT NULL PRIMARY KEY,
    name TEXT NOT NULL,
    color TEXT,
    -- A person removed while still used is archived, so past entries keep the name.
    is_archived INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);

-- One row per person of an activity. `id` derives from the two keys, so device
-- sync writes the same row for the same pair.
CREATE TABLE spending_activity_people (
    id TEXT NOT NULL PRIMARY KEY,
    activity_id TEXT NOT NULL,
    person_id TEXT NOT NULL,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    FOREIGN KEY (activity_id) REFERENCES activities(id) ON DELETE CASCADE,
    FOREIGN KEY (person_id) REFERENCES spending_people(id) ON DELETE CASCADE,
    UNIQUE (activity_id, person_id)
);

CREATE INDEX idx_spending_activity_people_person ON spending_activity_people(person_id);
