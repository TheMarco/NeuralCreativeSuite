//! Per-editor choices only. Never persist questions, passages, handles or answers.
use super::*;
use rusqlite::params;

impl Hub {
    pub fn help_enabled(&self, app: &str, revision: &str) -> Result<bool> {
        if !catalog::APPS.contains(&app) {
            return Err(Error("PEER_DENIED"));
        }
        Ok(self.db.query_row(
            "SELECT EXISTS(SELECT 1 FROM settings WHERE key=? AND value=1)",
            [format!("help.v1.{revision}.{app}")],
            |r| r.get(0),
        )?)
    }

    pub fn help_access(&self, app: &str, revision: &str, enabled: bool) -> Result<()> {
        if !catalog::APPS.contains(&app) {
            return Err(Error("PEER_DENIED"));
        }
        self.db.execute(
            "INSERT OR REPLACE INTO settings(key,value) VALUES(?,?)",
            params![format!("help.v1.{revision}.{app}"), enabled],
        )?;
        Ok(())
    }

    pub fn forget_help_access(&self) -> Result<()> {
        self.db
            .execute("DELETE FROM settings WHERE key GLOB 'help.v1.*'", [])?;
        Ok(())
    }
}
