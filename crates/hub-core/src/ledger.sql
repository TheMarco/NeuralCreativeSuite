INSERT INTO profiles VALUES ('user','local');
CREATE TABLE settings (key TEXT PRIMARY KEY, value INTEGER NOT NULL);
INSERT INTO settings VALUES ('offline',1);
CREATE TABLE job_transitions (
  seq INTEGER PRIMARY KEY AUTOINCREMENT, app TEXT NOT NULL, job TEXT NOT NULL,
  revision INTEGER NOT NULL, status TEXT NOT NULL, at_ms INTEGER NOT NULL,
  UNIQUE(app,job,revision)
);
CREATE TRIGGER creation AFTER INSERT ON jobs BEGIN
 INSERT INTO job_transitions(app,job,revision,status,at_ms) VALUES(new.app,new.id,new.revision,new.status,new.created_ms);
END;
CREATE TRIGGER transition AFTER UPDATE OF status ON jobs BEGIN
 INSERT INTO job_transitions(app,job,revision,status,at_ms) VALUES(new.app,new.id,new.revision,new.status,new.updated_ms);
END;
CREATE TABLE offers (
 id TEXT PRIMARY KEY, app TEXT NOT NULL, kinds TEXT NOT NULL, expires INTEGER NOT NULL,
 state TEXT NOT NULL CHECK(state IN ('open','queued','ready','failed','cancelled','accepted','rejected','expired')),
 job TEXT UNIQUE, receipt TEXT
);
CREATE TABLE results (job TEXT PRIMARY KEY, descriptor TEXT NOT NULL);
CREATE TABLE import_items (import_id TEXT NOT NULL, source_hash TEXT NOT NULL, disposition TEXT NOT NULL,
 PRIMARY KEY(import_id,source_hash));
CREATE TABLE source_receipts (import_id TEXT PRIMARY KEY, receipt TEXT NOT NULL,epoch INTEGER NOT NULL);
CREATE TABLE tool_aliases (connection TEXT NOT NULL, tool TEXT NOT NULL, operation TEXT NOT NULL, schema_hash TEXT NOT NULL,PRIMARY KEY(connection,tool));
CREATE TABLE vault_intents (binding TEXT NOT NULL, generation INTEGER NOT NULL,slot TEXT NOT NULL UNIQUE, state TEXT NOT NULL, PRIMARY KEY(binding,generation));
CREATE TABLE reservations (job TEXT PRIMARY KEY, account TEXT NOT NULL, units INTEGER NOT NULL CHECK(units>=0),state TEXT NOT NULL);
CREATE TABLE consents(plan TEXT PRIMARY KEY,app TEXT NOT NULL,epoch INTEGER NOT NULL,expires INTEGER NOT NULL,consumed INTEGER NOT NULL);
PRAGMA user_version=1;
