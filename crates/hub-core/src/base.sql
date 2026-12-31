PRAGMA foreign_keys = ON;

CREATE TABLE profiles (
  id TEXT PRIMARY KEY NOT NULL,
  domain TEXT NOT NULL
);

CREATE TABLE connections (
  profile TEXT NOT NULL REFERENCES profiles(id),
  id TEXT NOT NULL,
  definition TEXT NOT NULL,
  definition_rev INTEGER NOT NULL CHECK(definition_rev > 0),
  endpoint_binding TEXT NOT NULL,
  auth_ref TEXT,
  auth_generation INTEGER NOT NULL DEFAULT 0,
  state TEXT NOT NULL CHECK(state IN
    ('staged','disabled','review','ready','reconnect','revoked','forgotten')),
  epoch INTEGER NOT NULL DEFAULT 1 CHECK(epoch > 0),
  PRIMARY KEY(profile,id)
);

CREATE TABLE grants (
  profile TEXT NOT NULL,
  connection TEXT NOT NULL,
  app TEXT NOT NULL,
  operation TEXT NOT NULL,
  operation_rev INTEGER NOT NULL,
  policy_ref TEXT NOT NULL,
  expires_ms INTEGER,
  epoch INTEGER NOT NULL,
  PRIMARY KEY(profile,connection,app,operation),
  FOREIGN KEY(profile,connection) REFERENCES connections(profile,id)
);

CREATE TABLE imports (
  profile TEXT NOT NULL REFERENCES profiles(id),
  id TEXT NOT NULL,
  source_app TEXT NOT NULL,
  source_instance TEXT NOT NULL,
  snapshot_mac TEXT NOT NULL,
  phase TEXT NOT NULL,
  created_ms INTEGER NOT NULL,
  PRIMARY KEY(profile,id),
  UNIQUE(profile,source_app,source_instance,snapshot_mac),
  UNIQUE(profile,id,source_app,source_instance)
);

CREATE TABLE routes (
  profile TEXT NOT NULL,
  source_app TEXT NOT NULL,
  source_instance TEXT NOT NULL,
  legacy_id TEXT NOT NULL,
  import_id TEXT NOT NULL,
  connection TEXT NOT NULL,
  owner TEXT NOT NULL CHECK(owner IN ('legacy','frozen','hub','retired')),
  epoch INTEGER NOT NULL,
  PRIMARY KEY(profile,source_app,source_instance,legacy_id),
  FOREIGN KEY(profile,import_id,source_app,source_instance)
    REFERENCES imports(profile,id,source_app,source_instance),
  FOREIGN KEY(profile,connection) REFERENCES connections(profile,id)
);

CREATE TABLE jobs (
  profile TEXT NOT NULL,
  app TEXT NOT NULL,
  id TEXT NOT NULL,
  intent TEXT NOT NULL,
  plan_id TEXT NOT NULL,
  plan_mac TEXT NOT NULL,
  connection TEXT NOT NULL,
  operation TEXT NOT NULL,
  operation_rev INTEGER NOT NULL,
  permission_epoch INTEGER NOT NULL,
  status TEXT NOT NULL,
  revision INTEGER NOT NULL CHECK(revision > 0),
  receipt_ref TEXT,
  created_ms INTEGER NOT NULL,
  updated_ms INTEGER NOT NULL,
  PRIMARY KEY(profile,app,id),
  UNIQUE(profile,app,intent),
  UNIQUE(profile,app,plan_id),
  FOREIGN KEY(profile,connection) REFERENCES connections(profile,id)
);

CREATE TABLE artifacts (
  profile TEXT NOT NULL,
  app TEXT NOT NULL,
  id TEXT NOT NULL,
  job TEXT NOT NULL,
  spool_key TEXT NOT NULL UNIQUE,
  content_type TEXT NOT NULL,
  bytes INTEGER NOT NULL CHECK(bytes >= 0),
  sha256 TEXT NOT NULL CHECK(length(sha256) = 64),
  expires_ms INTEGER NOT NULL,
  PRIMARY KEY(profile,app,id),
  FOREIGN KEY(profile,app,job) REFERENCES jobs(profile,app,id)
);

CREATE INDEX job_status_idx ON jobs(profile,app,status,updated_ms);
CREATE INDEX spool_expiry_idx ON artifacts(expires_ms);
