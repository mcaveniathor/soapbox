//! Everything the service remembers, in one SQLite file.

use std::collections::BTreeMap;
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rusqlite::{Connection, OptionalExtension, Transaction, params};
use skillratings::MultiTeamOutcome;
use skillratings::weng_lin::{WengLinConfig, WengLinRating, weng_lin_multi_team};

use super::config::Tier;
use crate::service::api::{Key, Report};
use crate::service::{Profile, Rank, RankedMatch, RankedPlayer};

pub(super) type Result<T> = rusqlite::Result<T>;

/// Seconds since 1970.
pub(super) fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs() as i64
}

/// The steps from an empty file to the newest version of it. Never change
/// one that has been used; add another.
const STEPS: [&str; 1] = ["
    CREATE TABLE secrets (name TEXT PRIMARY KEY, value BLOB NOT NULL);
    CREATE TABLE accounts (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        kind TEXT NOT NULL,
        key TEXT NOT NULL,
        name TEXT NOT NULL,
        created INTEGER NOT NULL,
        rating REAL NOT NULL,
        uncertainty REAL NOT NULL,
        matches INTEGER NOT NULL DEFAULT 0,
        wins INTEGER NOT NULL DEFAULT 0,
        left_early INTEGER NOT NULL DEFAULT 0,
        wait_until INTEGER NOT NULL DEFAULT 0,
        UNIQUE (kind, key)
    );
    CREATE TABLE sessions (
        hash BLOB PRIMARY KEY,
        account INTEGER NOT NULL REFERENCES accounts ON DELETE CASCADE,
        ends INTEGER NOT NULL
    );
    CREATE TABLE stats (
        account INTEGER NOT NULL REFERENCES accounts ON DELETE CASCADE,
        name TEXT NOT NULL,
        value INTEGER NOT NULL,
        PRIMARY KEY (account, name)
    );
    CREATE TABLE matches (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        server TEXT NOT NULL,
        started INTEGER NOT NULL,
        ended INTEGER
    );
    -- An account that was deleted leaves its place empty.
    CREATE TABLE match_players (
        match INTEGER NOT NULL REFERENCES matches ON DELETE CASCADE,
        account INTEGER REFERENCES accounts ON DELETE SET NULL,
        team INTEGER NOT NULL,
        place INTEGER,
        left_early INTEGER NOT NULL DEFAULT 0
    );
    CREATE INDEX match_players_account ON match_players (account);
    CREATE INDEX match_players_match ON match_players (match);
"];

pub(super) struct Db {
    file: Connection,
}

/// How someone proved who they are, and what the service knows them by.
#[derive(Clone, PartialEq, Debug)]
pub(super) struct Account {
    pub id: u64,
    pub name: String,
    pub steam_id: Option<u64>,
    pub rating: WengLinRating,
    pub matches: u32,
    /// They left a match and can't start another before this time.
    pub wait_until: i64,
}

impl Account {
    /// A number that is only high once the service is sure of it.
    pub fn skill(&self) -> f64 {
        self.rating.rating - 2.0 * self.rating.uncertainty
    }
}

const DAY: i64 = 24 * 60 * 60;
const SESSION_DAYS: i64 = 30;
/// A match whose server was never heard from again.
const LONGEST_MATCH: i64 = DAY / 4;
/// The wait after leaving early the first time. It doubles every time.
const FIRST_WAIT: i64 = 5 * 60;

impl Db {
    pub fn open(path: &Path) -> Result<Self> {
        Self::prepare(Connection::open(path)?)
    }

    fn prepare(mut file: Connection) -> Result<Self> {
        file.busy_timeout(Duration::from_secs(5))?;
        // Readers and backups don't hold up writing.
        file.pragma_update(None, "journal_mode", "WAL")?;
        file.pragma_update(None, "synchronous", "FULL")?;
        file.pragma_update(None, "foreign_keys", true)?;
        file.pragma_update(None, "secure_delete", true)?;
        let done: usize = file.pragma_query_value(None, "user_version", |row| row.get(0))?;
        for (i, step) in STEPS.iter().enumerate().skip(done) {
            let step_by_step = file.transaction()?;
            step_by_step.execute_batch(step)?;
            step_by_step.pragma_update(None, "user_version", i + 1)?;
            step_by_step.commit()?;
        }
        Ok(Self { file })
    }

    /// A secret that stays the same, made the first time it's needed.
    pub fn secret(&self, name: &str, make: impl FnOnce() -> Key) -> Result<Key> {
        self.file.execute("INSERT OR IGNORE INTO secrets VALUES (?1, ?2)", params![name, make()])?;
        self.file.query_row("SELECT value FROM secrets WHERE name = ?1", [name], |row| row.get(0))
    }

    /// Copy everything to a new file, while the service runs.
    pub fn back_up(&self, to: &Path) -> Result<()> {
        self.file.execute("VACUUM INTO ?1", [to.to_string_lossy()])?;
        Ok(())
    }

    /// Find an account, or make one.
    pub fn account(&self, kind: &str, key: &str, name: &str) -> Result<u64> {
        let new = WengLinRating::new();
        self.file.query_row(
            "INSERT INTO accounts (kind, key, name, created, rating, uncertainty) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT (kind, key) DO UPDATE SET name = excluded.name RETURNING id",
            params![kind, key, name, now(), new.rating, new.uncertainty],
            |row| row.get(0),
        )
    }

    /// Remember that whoever has the secret with this hash is this account.
    pub fn start_session(&self, hash: &[u8], account: u64) -> Result<()> {
        self.file.execute("DELETE FROM sessions WHERE ends < ?1", [now()])?;
        self.file
            .execute("INSERT INTO sessions VALUES (?1, ?2, ?3)", params![hash, account, now() + SESSION_DAYS * DAY])?;
        Ok(())
    }

    pub fn by_session(&self, hash: &[u8]) -> Result<Option<Account>> {
        let id = self.file.query_row(
            "SELECT account FROM sessions WHERE hash = ?1 AND ends > ?2",
            params![hash, now()],
            |row| row.get(0),
        );
        id.optional()?.map(|id| self.by_id(id)).transpose()
    }

    pub fn by_id(&self, id: u64) -> Result<Account> {
        self.file.query_row(
            "SELECT id, name, kind, key, rating, uncertainty, matches, wait_until FROM accounts WHERE id = ?1",
            [id],
            |row| {
                let (kind, key): (String, String) = (row.get(2)?, row.get(3)?);
                Ok(Account {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    steam_id: key.parse().ok().filter(|_| kind == "steam"),
                    rating: WengLinRating { rating: row.get(4)?, uncertainty: row.get(5)? },
                    matches: row.get(6)?,
                    wait_until: row.get(7)?,
                })
            },
        )
    }

    /// Forget someone. Matches they played keep an empty place.
    pub fn delete(&self, id: u64) -> Result<()> {
        self.file.execute("DELETE FROM accounts WHERE id = ?1", [id])?;
        Ok(())
    }

    /// The same, for someone who asks by mail. Returns whether there was such an account.
    pub fn delete_by_key(&self, kind: &str, key: &str) -> Result<bool> {
        Ok(self.file.execute("DELETE FROM accounts WHERE kind = ?1 AND key = ?2", [kind, key])? > 0)
    }

    /// What the player and others may see.
    pub fn profile(&self, id: u64, tiers: &[Tier], sure_after: u32) -> Result<Profile> {
        let account = self.by_id(id)?;
        let wins = self.file.query_row("SELECT wins FROM accounts WHERE id = ?1", [id], |row| row.get(0))?;
        let mut stats = self.file.prepare_cached("SELECT name, value FROM stats WHERE account = ?1")?;
        let stats = stats.query_map([id], |row| Ok((row.get(0)?, row.get(1)?)))?.collect::<Result<BTreeMap<_, _>>>()?;
        let left = sure_after.saturating_sub(account.matches);
        Ok(Profile {
            account: account.id,
            steam_id: account.steam_id,
            name: account.name.clone(),
            rank: Rank {
                tier: (left == 0).then(|| tier(tiers, account.skill())).flatten(),
                matches_until_tier: left,
                matches: account.matches,
                wins,
            },
            stats,
            written: now(),
        })
    }

    /// Write down a match that is about to start.
    pub fn start_match(&mut self, server: u64, teams: &[(u64, usize)]) -> Result<u64> {
        let change = self.file.transaction()?;
        change.execute("INSERT INTO matches (server, started) VALUES (?1, ?2)", params![server.to_string(), now()])?;
        let id = change.last_insert_rowid() as u64;
        for (account, team) in teams {
            change.execute(
                "INSERT INTO match_players (match, account, team) VALUES (?1, ?2, ?3)",
                params![id, account, team],
            )?;
        }
        change.commit()?;
        Ok(id)
    }

    /// The match a server has to play, if there is one.
    pub fn match_on(&self, server: u64) -> Result<Option<RankedMatch>> {
        let id = self.file.query_row(
            "SELECT id FROM matches WHERE server = ?1 AND ended IS NULL AND started > ?2",
            params![server.to_string(), now() - LONGEST_MATCH],
            |row| row.get(0),
        );
        let Some(id) = id.optional()? else { return Ok(None) };
        let mut players = self.file.prepare_cached(
            "SELECT account, team, name, kind, key FROM match_players JOIN accounts ON accounts.id = account
             WHERE match = ?1 ORDER BY team, account",
        )?;
        let players = players.query_map([id], |row| {
            let (kind, key): (String, String) = (row.get(3)?, row.get(4)?);
            Ok(RankedPlayer {
                account: row.get(0)?,
                team: row.get(1)?,
                name: row.get(2)?,
                steam_id: key.parse().ok().filter(|_| kind == "steam"),
            })
        })?;
        Ok(Some(RankedMatch { id, players: players.collect::<Result<_>>()? }))
    }

    /// The server of the match someone is in.
    pub fn playing_on(&self, account: u64) -> Result<Option<u64>> {
        let server = self.file.query_row(
            "SELECT server FROM matches JOIN match_players ON match = matches.id
             WHERE account = ?1 AND ended IS NULL AND started > ?2 ORDER BY matches.id DESC",
            params![account, now() - LONGEST_MATCH],
            |row| row.get::<_, String>(0),
        );
        Ok(server.optional()?.and_then(|s| s.parse().ok()))
    }

    /// Give up on the match of a server that is gone, if it started this many
    /// seconds ago. Nobody's rank changes. Returns whether there was one.
    pub fn drop_old_match(&self, server: u64, age: i64) -> Result<bool> {
        let dropped = self.file.execute(
            "UPDATE matches SET ended = ?1 WHERE server = ?2 AND ended IS NULL AND started < ?3",
            params![now(), server.to_string(), now() - age],
        )?;
        Ok(dropped > 0)
    }

    /// Take a result. Doing it twice changes nothing, because a server that
    /// didn't hear the answer sends it again.
    pub fn finish_match(&mut self, report: &Report) -> Result<bool> {
        let change = self.file.transaction()?;
        let open = change
            .execute("UPDATE matches SET ended = ?1 WHERE id = ?2 AND ended IS NULL", params![now(), report.id])?;
        if open == 0 {
            return Ok(false);
        }
        let players = players_of(&change, report.id)?;
        let new = new_ratings(&players, report);
        for player in &players {
            let Some(reported) = report.players.iter().find(|p| p.account == player.account) else { continue };
            let place = report.places.get(player.team);
            change.execute(
                "UPDATE match_players SET place = ?1, left_early = ?2 WHERE match = ?3 AND account = ?4",
                params![place, reported.left, report.id, player.account],
            )?;
            if let Some(rating) = new.get(&player.account) {
                let won = place == Some(&1) && !reported.left;
                change.execute(
                    "UPDATE accounts SET rating = ?1, uncertainty = ?2, matches = matches + 1, wins = wins + ?3
                     WHERE id = ?4",
                    params![rating.rating, rating.uncertainty, won, player.account],
                )?;
                let own = [("matches", 1), ("wins", u64::from(won))];
                let game = reported.stats.iter().map(|(name, n)| (name.as_str(), *n)).filter(|(name, _)| {
                    // These two are ours to count.
                    !matches!(*name, "matches" | "wins")
                });
                for (name, n) in own.into_iter().chain(game).filter(|(_, n)| *n > 0) {
                    change.execute(
                        "INSERT INTO stats VALUES (?1, ?2, ?3)
                         ON CONFLICT (account, name) DO UPDATE SET value = value + excluded.value",
                        params![player.account, name, n],
                    )?;
                }
            }
            if reported.left {
                let before: u32 =
                    change
                        .query_row("SELECT left_early FROM accounts WHERE id = ?1", [player.account], |r| r.get(0))?;
                let wait = (FIRST_WAIT << before.min(8)).min(DAY);
                change.execute(
                    "UPDATE accounts SET left_early = left_early + 1, wait_until = ?1 WHERE id = ?2",
                    params![now() + wait, player.account],
                )?;
            } else {
                // It counts less the longer someone behaves.
                change.execute(
                    "UPDATE accounts SET left_early = max(left_early - 1, 0) WHERE id = ?1 AND matches % 10 = 0",
                    [player.account],
                )?;
            }
        }
        change.commit()?;
        Ok(true)
    }
}

/// The name of the highest tier that a skill reaches.
fn tier(tiers: &[Tier], skill: f64) -> Option<String> {
    tiers.iter().filter(|t| skill >= t.from).max_by(|a, b| a.from.total_cmp(&b.from)).map(|t| t.name.clone())
}

struct InMatch {
    account: u64,
    team: usize,
    rating: WengLinRating,
}

fn players_of(change: &Transaction, id: u64) -> Result<Vec<InMatch>> {
    let mut players = change.prepare(
        "SELECT account, team, rating, uncertainty FROM match_players JOIN accounts ON accounts.id = account
         WHERE match = ?1 ORDER BY team, account",
    )?;
    let players = players.query_map([id], |row| {
        let rating = WengLinRating { rating: row.get(2)?, uncertainty: row.get(3)? };
        Ok(InMatch { account: row.get(0)?, team: row.get(1)?, rating })
    })?;
    players.collect()
}

/// Everyone's rating after a match. Those who left early get what they would
/// have if their team had come last.
fn new_ratings(players: &[InMatch], report: &Report) -> BTreeMap<u64, WengLinRating> {
    let mut new = BTreeMap::new();
    let teams: Vec<Vec<&InMatch>> =
        (0..report.places.len()).map(|t| players.iter().filter(|p| p.team == t).collect()).collect();
    let counted: Vec<usize> = (0..teams.len()).filter(|t| !teams[*t].is_empty()).collect();
    if counted.len() < 2 {
        return new;
    }
    let ratings: Vec<Vec<WengLinRating>> = teams.iter().map(|team| team.iter().map(|p| p.rating).collect()).collect();
    let rate = |places: &[u32]| {
        let input: Vec<_> =
            counted.iter().map(|&t| (&ratings[t][..], MultiTeamOutcome::new(places[t] as usize))).collect();
        weng_lin_multi_team(&input, &WengLinConfig::new())
    };
    let last = report.places.iter().max().copied().unwrap_or(1) + 1;
    let usual = rate(&report.places);
    for (i, &team) in counted.iter().enumerate() {
        let left = |p: &InMatch| report.players.iter().any(|r| r.account == p.account && r.left);
        let worst = teams[team].iter().any(|p| left(p)).then(|| {
            let mut places = report.places.clone();
            places[team] = last;
            rate(&places)
        });
        for (n, player) in teams[team].iter().enumerate() {
            let from = worst.as_ref().filter(|_| left(player)).unwrap_or(&usual);
            new.insert(player.account, from[i][n]);
        }
    }
    new
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::service::api::PlayerReport;

    fn db() -> (Db, Vec<u64>) {
        let db = Db::prepare(Connection::open_in_memory().unwrap()).unwrap();
        let ids = ["Ada", "Ben", "Cy", "Dee"].map(|name| db.account("test", name, name).unwrap());
        (db, ids.into())
    }

    fn report(id: u64, places: &[u32], accounts: &[u64], left: &[u64]) -> Report {
        let player = |&account: &u64| PlayerReport {
            account,
            left: left.contains(&account),
            stats: [("hits".to_string(), 3)].into(),
        };
        Report { id, places: places.into(), players: accounts.iter().map(player).collect() }
    }

    fn skill(db: &Db, id: u64) -> f64 {
        db.by_id(id).unwrap().rating.rating
    }

    #[test]
    fn a_result_counts_once() {
        let (mut db, all) = db();
        let teams: Vec<_> = all.iter().enumerate().map(|(team, id)| (*id, team)).collect();
        let id = db.start_match(5, &teams).unwrap();
        assert_eq!(db.match_on(5).unwrap().unwrap().players.len(), 4);
        assert_eq!(db.playing_on(all[2]).unwrap(), Some(5));
        let result = report(id, &[1, 2, 3, 4], &all, &[]);
        assert!(db.finish_match(&result).unwrap());
        let after: Vec<f64> = all.iter().map(|id| skill(&db, *id)).collect();
        assert!(after.is_sorted_by(|a, b| a > b), "{after:?}");
        assert!(!db.finish_match(&result).unwrap());
        assert_eq!(after, all.iter().map(|id| skill(&db, *id)).collect::<Vec<_>>());
        assert_eq!((db.match_on(5).unwrap(), db.playing_on(all[2]).unwrap()), (None, None));
        let ada = db.profile(all[0], &[], 5).unwrap();
        assert_eq!((ada.rank.matches, ada.rank.wins, ada.rank.matches_until_tier), (1, 1, 4));
        assert_eq!(ada.stats, [("hits".to_string(), 3), ("matches".to_string(), 1), ("wins".to_string(), 1)].into());
    }

    #[test]
    fn leaving_costs_more_than_losing() {
        let (mut db, all) = db();
        let teams = [(all[0], 0), (all[1], 0), (all[2], 1), (all[3], 1)];
        let id = db.start_match(5, &teams).unwrap();
        // Ben left, and his team won without him.
        db.finish_match(&report(id, &[1, 2], &all, &[all[1]])).unwrap();
        let new = WengLinRating::new().rating;
        assert!(skill(&db, all[0]) > new && skill(&db, all[1]) < new && skill(&db, all[2]) < new);
        assert!(db.by_id(all[1]).unwrap().wait_until > now() + FIRST_WAIT - 5);
        assert_eq!(db.by_id(all[0]).unwrap().wait_until, 0);
        // A match that was called off changes nobody's rank, but still counts as leaving.
        let id = db.start_match(5, &teams).unwrap();
        let before = skill(&db, all[2]);
        db.finish_match(&report(id, &[], &all, &[all[1]])).unwrap();
        assert_eq!(skill(&db, all[2]), before);
        assert!(db.by_id(all[1]).unwrap().wait_until > now() + 2 * FIRST_WAIT - 5);
    }

    #[test]
    fn a_match_whose_server_is_gone_ends() {
        let (mut db, all) = db();
        db.start_match(5, &[(all[0], 0), (all[1], 1)]).unwrap();
        assert!(!db.drop_old_match(5, 60).unwrap() && db.playing_on(all[0]).unwrap().is_some());
        assert!(db.drop_old_match(5, -1).unwrap() && db.playing_on(all[0]).unwrap().is_none());
    }

    #[test]
    fn deleting_leaves_nothing_behind() {
        let (mut db, all) = db();
        db.start_session(b"secret", all[0]).unwrap();
        let id = db.start_match(5, &[(all[0], 0), (all[1], 1)]).unwrap();
        assert_eq!(db.by_session(b"secret").unwrap().unwrap().name, "Ada");
        db.delete(all[0]).unwrap();
        assert_eq!(db.by_session(b"secret").unwrap(), None);
        // The match can still end.
        assert!(db.finish_match(&report(id, &[1, 2], &all[..2], &[])).unwrap());
        assert_eq!(db.by_id(all[1]).unwrap().rating, WengLinRating::new());
        assert!(!db.delete_by_key("test", "Ada").unwrap() && db.delete_by_key("test", "Ben").unwrap());
        assert_ne!(db.account("test", "Ada", "Ada").unwrap(), all[0]);
    }

    #[test]
    fn a_backup_has_everything() {
        let (db, all) = db();
        let to = std::env::temp_dir().join(format!("soapbox-backup-{}.db", std::process::id()));
        let _ = std::fs::remove_file(&to);
        db.back_up(&to).unwrap();
        let copy = Db::open(&to).unwrap();
        assert_eq!(copy.by_id(all[3]).unwrap(), db.by_id(all[3]).unwrap());
        drop(copy);
        std::fs::remove_file(&to).unwrap();
    }

    #[test]
    fn the_highest_tier_reached_counts() {
        let tiers = [("Gold", 20.0), ("Bronze", 0.0), ("Silver", 10.0)].map(|(n, from)| Tier { name: n.into(), from });
        assert_eq!(tier(&tiers, 12.0).as_deref(), Some("Silver"));
        assert_eq!(tier(&tiers, 50.0).as_deref(), Some("Gold"));
        assert_eq!(tier(&tiers, -1.0), None);
    }
}
