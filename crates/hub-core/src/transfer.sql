CREATE TABLE handoffs (
  job TEXT PRIMARY KEY REFERENCES offers(job),
  origin TEXT NOT NULL CHECK(origin IN ('chroma','audacity')),
  source TEXT NOT NULL,
  UNIQUE (origin,source)
);
CREATE INDEX offers_app_state ON offers(app, state, expires);
PRAGMA user_version=2;
