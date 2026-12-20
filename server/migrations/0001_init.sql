-- Diagrams owned by the server, so a library follows its owner between
-- machines instead of living in one browser's IndexedDB.
CREATE TABLE IF NOT EXISTS diagrams (
    id          TEXT PRIMARY KEY NOT NULL,
    name        TEXT NOT NULL,
    code        TEXT NOT NULL,
    config      TEXT NOT NULL,
    favorite    INTEGER NOT NULL DEFAULT 0,
    created_at  TEXT NOT NULL,
    updated_at  TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS diagrams_updated_at ON diagrams (updated_at DESC);

-- Comments anchor to a diagram, and optionally to one node or edge within it
-- so a remark can point at the thing it is about rather than the whole page.
CREATE TABLE IF NOT EXISTS comments (
    id          TEXT PRIMARY KEY NOT NULL,
    diagram_id  TEXT NOT NULL REFERENCES diagrams (id) ON DELETE CASCADE,
    anchor      TEXT,
    author      TEXT NOT NULL,
    body        TEXT NOT NULL,
    resolved    INTEGER NOT NULL DEFAULT 0,
    created_at  TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS comments_diagram ON comments (diagram_id, created_at);
