-- Receipts, invoices, contracts and other papers the user keeps in the app.

CREATE TABLE documents (
    id TEXT NOT NULL PRIMARY KEY,
    kind TEXT NOT NULL,
    name TEXT NOT NULL,
    content_type TEXT NOT NULL,
    size INTEGER NOT NULL,
    -- The day on the document itself, as YYYY-MM-DD.
    document_date TEXT NOT NULL,
    note TEXT,
    -- The entry this document proves. Deleting the entry keeps the document.
    activity_id TEXT,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    FOREIGN KEY (activity_id) REFERENCES activities(id) ON DELETE SET NULL
);

CREATE INDEX idx_documents_activity ON documents(activity_id);

-- Kept apart so that listing documents never reads the files.
CREATE TABLE document_files (
    document_id TEXT NOT NULL PRIMARY KEY,
    content BLOB NOT NULL,
    FOREIGN KEY (document_id) REFERENCES documents(id) ON DELETE CASCADE
);
