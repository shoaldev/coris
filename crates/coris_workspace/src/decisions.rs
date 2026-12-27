//! Keeps the log of decisions (`094`) in the state database: an ordered
//! queue and a connection of its own, written from the background executor,
//! so that no decision waits for it. The JSON of an entry is opaque here.

use std::collections::VecDeque;
use std::sync::{Mutex, MutexGuard, PoisonError};

use rusqlite::{Connection, TransactionBehavior, params};

use crate::state::Database;
use crate::{StateError, WorkspaceKey};

const DAY: i64 = 24 * 60 * 60 * 1000;
/// How long an entry is kept (FR-007), in Unix milliseconds as all times.
pub const KEPT: i64 = 90 * DAY;

/// An entry to be written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewDecision {
    pub at: i64,
    /// The session it goes with, if any.
    pub session: Option<String>,
    pub json: String,
}

/// What is stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredDecision {
    /// Grows with each one written.
    pub id: i64,
    pub at: i64,
    pub what: Stored,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stored {
    Entry(String),
    /// This many could not be written, from this time to the row's.
    Gap {
        from: i64,
        missing: i64,
    },
}

/// The log of one workspace, the newest first.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Decisions {
    /// When it was started, by the first window or by "Clear".
    pub since: i64,
    pub rows: Vec<StoredDecision>,
}

enum Job {
    Add(WorkspaceKey, Vec<NewDecision>),
    DeleteSession(WorkspaceKey, String),
    Clear(WorkspaceKey, i64),
}

/// The entries that could not be written since the last one that was.
struct Gap {
    key: WorkspaceKey,
    from: i64,
    to: i64,
    missing: i64,
}

/// See the module; made by [`crate::StateStore::decision_log`].
pub struct DecisionLog {
    database: Database,
    /// Opened by the first job. Held while jobs are written.
    conn: Mutex<Option<Connection>>,
    jobs: Mutex<VecDeque<Job>>,
    gaps: Mutex<Vec<Gap>>,
    /// When entries that are too old were last removed.
    pruned: Mutex<i64>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl DecisionLog {
    pub(crate) fn new(database: Database) -> Self {
        Self {
            database,
            conn: Mutex::default(),
            jobs: Mutex::default(),
            gaps: Mutex::default(),
            pruned: Mutex::new(i64::MIN),
        }
    }

    /// Queues entries; never waits for a write.
    pub fn add(&self, key: &WorkspaceKey, entries: Vec<NewDecision>) {
        self.push(Job::Add(key.clone(), entries));
    }

    /// Queues the removal of a deleted session's entries.
    pub fn delete_session(&self, key: &WorkspaceKey, session: &str) {
        self.push(Job::DeleteSession(key.clone(), session.to_owned()));
    }

    /// Queues the removal of all entries of the workspace; the log starts
    /// again `now`.
    pub fn clear(&self, key: &WorkspaceKey, now: i64) {
        self.push(Job::Clear(key.clone(), now));
    }

    fn push(&self, job: Job) {
        lock(&self.jobs).push_back(job);
    }

    /// Writes every queued job, in order. A failure names the first reason;
    /// entries that could not be written are dropped and leave a gap, which
    /// is written with the next entry that can be. The removal of a deleted
    /// session's entries is tried again with the next run.
    pub fn run(&self, now: i64) -> Result<(), StateError> {
        let mut conn = lock(&self.conn);
        let mut result = self.prune(&mut conn, now);
        let mut again = Vec::new();
        loop {
            // Not in the `while let`, which would hold the queue's lock.
            let Some(job) = lock(&self.jobs).pop_front() else {
                lock(&self.jobs).extend(again);
                return result;
            };
            let written = self.connected(&mut conn).and_then(|c| self.write(c, &job));
            if let Err(error) = written {
                match job {
                    Job::Add(key, entries) => self.missed(&key, &entries),
                    Job::DeleteSession(..) => again.push(job),
                    Job::Clear(..) => {}
                }
                result = result.and(Err(error));
            }
        }
    }

    fn write(&self, conn: &mut Connection, job: &Job) -> Result<(), StateError> {
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        match job {
            Job::Add(key, entries) => {
                let mut insert = tx.prepare_cached(
                    "INSERT INTO decision (workspace_key, session, at, json, gap_from, missing)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                )?;
                for gap in lock(&self.gaps).iter().filter(|g| g.key == *key) {
                    insert.execute(params![
                        key.as_str(),
                        None::<String>,
                        gap.to,
                        "",
                        gap.from,
                        gap.missing
                    ])?;
                }
                for entry in entries {
                    insert.execute(params![
                        key.as_str(),
                        entry.session,
                        entry.at,
                        entry.json,
                        None::<i64>,
                        None::<i64>
                    ])?;
                }
            }
            Job::DeleteSession(key, session) => {
                tx.execute(
                    "DELETE FROM decision WHERE workspace_key = ?1 AND session = ?2",
                    params![key.as_str(), session],
                )?;
            }
            Job::Clear(key, now) => {
                tx.execute(
                    "DELETE FROM decision WHERE workspace_key = ?1",
                    params![key.as_str()],
                )?;
                tx.execute(
                    "INSERT OR REPLACE INTO decision_since (workspace_key, at) VALUES (?1, ?2)",
                    params![key.as_str(), now],
                )?;
            }
        }
        tx.commit()?;
        match job {
            Job::Add(key, _) => lock(&self.gaps).retain(|g| g.key != *key),
            // What was removed is not left in the write-ahead log either.
            Job::Clear(..) | Job::DeleteSession(..) => {
                let _ = conn.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()));
            }
        }
        Ok(())
    }

    fn missed(&self, key: &WorkspaceKey, entries: &[NewDecision]) {
        let (Some(first), Some(last)) = (entries.first(), entries.last()) else {
            return;
        };
        let mut gaps = lock(&self.gaps);
        match gaps.iter_mut().find(|g| g.key == *key) {
            Some(gap) => {
                gap.to = gap.to.max(last.at);
                gap.missing += entries.len() as i64;
            }
            None => gaps.push(Gap {
                key: key.clone(),
                from: first.at,
                to: last.at,
                missing: entries.len() as i64,
            }),
        }
    }

    /// At the first run and then once a day.
    fn prune(&self, conn: &mut Option<Connection>, now: i64) -> Result<(), StateError> {
        let mut pruned = lock(&self.pruned);
        if now.saturating_sub(*pruned) < DAY {
            return Ok(());
        }
        self.connected(conn)?
            .execute("DELETE FROM decision WHERE at < ?1", params![now - KEPT])?;
        *pruned = now;
        Ok(())
    }

    /// The log of a workspace; one that has none yet starts `now`. Only what
    /// was written after the row `after`, 0 for all. Blocks for as long as a
    /// job is written: for a background thread.
    pub fn read(&self, key: &WorkspaceKey, after: i64, now: i64) -> Result<Decisions, StateError> {
        let mut conn = lock(&self.conn);
        let conn = self.connected(&mut conn)?;
        conn.execute(
            "INSERT OR IGNORE INTO decision_since (workspace_key, at) VALUES (?1, ?2)",
            params![key.as_str(), now],
        )?;
        let since = conn.query_row(
            "SELECT at FROM decision_since WHERE workspace_key = ?1",
            params![key.as_str()],
            |r| r.get(0),
        )?;
        let mut statement = conn.prepare_cached(
            "SELECT id, at, json, gap_from, missing FROM decision
             WHERE workspace_key = ?1 AND id > ?2 ORDER BY at DESC, id DESC",
        )?;
        let rows = statement.query_map(params![key.as_str(), after], |r| {
            Ok(StoredDecision {
                id: r.get(0)?,
                at: r.get(1)?,
                what: match r.get(3)? {
                    Some(from) => Stored::Gap {
                        from,
                        missing: r.get(4)?,
                    },
                    None => Stored::Entry(r.get(2)?),
                },
            })
        })?;
        Ok(Decisions {
            since,
            rows: rows.collect::<Result<_, _>>()?,
        })
    }

    fn connected<'a>(
        &self,
        conn: &'a mut Option<Connection>,
    ) -> Result<&'a mut Connection, StateError> {
        if conn.is_none() {
            let opened = self.database.connect()?;
            opened.pragma_update(None, "synchronous", "NORMAL")?;
            // The text of what is removed is overwritten in the file.
            opened.pragma_update(None, "secure_delete", "ON")?;
            *conn = Some(opened);
        }
        Ok(conn.as_mut().expect("just opened"))
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::StateStore;

    fn key(name: &str) -> WorkspaceKey {
        WorkspaceKey::folder(Path::new(&format!("/nowhere/{name}")))
    }

    fn entry(at: i64, session: &str, json: &str) -> NewDecision {
        NewDecision {
            at,
            session: Some(session.into()),
            json: json.into(),
        }
    }

    fn texts(log: &DecisionLog, name: &str) -> Vec<String> {
        let read = log.read(&key(name), 0, 0).unwrap();
        let rows = read.rows.into_iter().map(|r| match r.what {
            Stored::Entry(json) => json,
            Stored::Gap { from, missing } => format!("gap {from}..{} {missing}", r.at),
        });
        rows.collect()
    }

    #[test]
    fn entries_come_back_newest_first_and_by_workspace() {
        let store = StateStore::in_memory();
        let log = store.decision_log();
        log.add(
            &key("w"),
            vec![entry(1, "a", "one"), entry(3, "b", "three")],
        );
        log.add(&key("w"), vec![entry(2, "a", "two")]);
        log.add(&key("x"), vec![entry(1, "a", "other")]);
        log.run(3).unwrap();
        assert_eq!(texts(&log, "w"), ["three", "two", "one"]);
        assert_eq!(texts(&log, "x"), ["other"]);
        let last = log.read(&key("w"), 0, 3).unwrap().rows[1].id;
        log.add(&key("w"), vec![entry(0, "a", "late")]);
        log.run(4).unwrap();
        let later = log.read(&key("w"), last, 4).unwrap().rows;
        assert_eq!(later.len(), 1);
        assert_eq!(later[0].what, Stored::Entry("late".into()));
        // A second window has the same list.
        assert_eq!(texts(&store.decision_log(), "w").len(), 4);
    }

    #[test]
    fn a_deleted_sessions_entries_go_with_it() {
        let store = StateStore::in_memory();
        let log = store.decision_log();
        log.add(&key("w"), vec![entry(1, "a", "one"), entry(2, "b", "two")]);
        log.add(&key("x"), vec![entry(1, "a", "other")]);
        log.delete_session(&key("w"), "a");
        log.run(2).unwrap();
        assert_eq!(texts(&log, "w"), ["two"]);
        assert_eq!(texts(&log, "x"), ["other"]);
        // When it does not work, it is tried again.
        let rename = |from: &str, to: &str| {
            let sql = format!("ALTER TABLE {from} RENAME TO {to}");
            store.conn.execute(&sql, []).unwrap();
        };
        rename("decision", "gone");
        log.delete_session(&key("w"), "b");
        assert!(log.run(3).is_err());
        rename("gone", "decision");
        log.run(4).unwrap();
        assert_eq!(texts(&log, "w"), [""; 0]);
    }

    #[test]
    fn old_entries_are_removed() {
        let store = StateStore::in_memory();
        let log = store.decision_log();
        log.add(
            &key("w"),
            vec![entry(1, "a", "old"), entry(DAY, "a", "kept")],
        );
        log.run(0).unwrap();
        // Not looked for again on the same day.
        log.run(DAY - 1).unwrap();
        assert_eq!(texts(&log, "w").len(), 2);
        log.run(KEPT + DAY).unwrap();
        assert_eq!(texts(&log, "w"), ["kept"]);
    }

    /// US4: the file holds none of the old text.
    #[test]
    fn clearing_leaves_nothing_in_the_files_and_starts_again() {
        let dir = tempfile::tempdir().unwrap();
        let store = StateStore::open(dir.path()).unwrap();
        let log = store.decision_log();
        assert_eq!(log.read(&key("w"), 0, 5).unwrap().since, 5);
        assert_eq!(log.read(&key("w"), 0, 6).unwrap().since, 5);
        let secret = "a-command-nobody-else-has";
        let many = (0..200).map(|n| entry(n, "a", secret)).collect();
        log.add(&key("w"), many);
        log.add(&key("x"), vec![entry(1, "a", "other")]);
        log.run(5).unwrap();
        let held = || {
            let files = std::fs::read_dir(dir.path()).unwrap();
            files.flatten().any(|f| {
                let bytes = std::fs::read(f.path()).unwrap();
                bytes.windows(secret.len()).any(|w| w == secret.as_bytes())
            })
        };
        assert!(held());
        log.clear(&key("w"), 9);
        log.run(9).unwrap();
        let read = log.read(&key("w"), 0, 10).unwrap();
        assert_eq!((read.since, read.rows.len()), (9, 0));
        assert_eq!(texts(&log, "x"), ["other"]);
        assert!(!held());
    }

    #[test]
    fn what_could_not_be_written_shows_as_a_gap() {
        let store = StateStore::in_memory();
        let log = store.decision_log();
        log.run(0).unwrap();
        let rename = |from: &str, to: &str| {
            let sql = format!("ALTER TABLE {from} RENAME TO {to}");
            store.conn.execute(&sql, []).unwrap();
        };
        log.add(&key("w"), vec![entry(1, "a", "one")]);
        log.run(1).unwrap();
        rename("decision", "gone");
        log.add(
            &key("w"),
            vec![entry(2, "a", "two"), entry(3, "a", "three")],
        );
        assert!(log.run(3).is_err());
        log.add(&key("w"), vec![entry(4, "a", "four")]);
        assert!(log.run(4).is_err());
        rename("gone", "decision");
        assert_eq!(texts(&log, "w"), ["one"]);
        log.add(&key("w"), vec![entry(5, "a", "five")]);
        log.run(5).unwrap();
        assert_eq!(texts(&log, "w"), ["five", "gap 2..4 3", "one"]);
        log.add(&key("w"), vec![entry(6, "a", "six")]);
        log.run(6).unwrap();
        assert_eq!(texts(&log, "w").len(), 4);
    }
}
