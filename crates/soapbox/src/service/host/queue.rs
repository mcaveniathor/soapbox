//! Who plays whom. It starts with people of about the same skill, and looks
//! further the longer someone waits.

use std::time::{Duration, Instant};

/// Someone who is looking for a ranked match.
#[derive(Clone, Debug)]
pub(super) struct Waiting {
    pub account: u64,
    pub skill: f64,
    pub version: String,
    pub since: Instant,
    /// When they last asked. They ask every other second.
    pub heard: Instant,
}

/// Someone who hasn't asked for this long has closed the game.
const SILENCE: Duration = Duration::from_secs(10);
/// How far apart two people's skills may be at first. New players start at
/// 8, and the best end up near 40.
const CLOSE: f64 = 4.0;
/// How much further that gets each second.
const WIDER: f64 = 0.25;

#[derive(Default, Debug)]
pub(super) struct Queue {
    pub waiting: Vec<Waiting>,
}

impl Queue {
    /// Someone asked. Keeps their place if they have one.
    pub fn ask(&mut self, account: u64, skill: f64, version: &str, now: Instant) {
        self.waiting.retain(|w| now.duration_since(w.heard) < SILENCE);
        match self.waiting.iter_mut().find(|w| w.account == account && w.version == version) {
            Some(waiting) => (waiting.heard, waiting.skill) = (now, skill),
            None => {
                self.leave(account);
                self.waiting.push(Waiting { account, skill, version: version.into(), since: now, heard: now });
            }
        }
    }

    pub fn leave(&mut self, account: u64) {
        self.waiting.retain(|w| w.account != account);
    }

    /// This many people who fit together, the one who has waited longest first.
    pub fn group(&self, size: usize, now: Instant) -> Option<Vec<Waiting>> {
        let mut waiting: Vec<&Waiting> =
            self.waiting.iter().filter(|w| now.duration_since(w.heard) < SILENCE).collect();
        waiting.sort_by_key(|w| w.since);
        waiting.iter().find_map(|first| {
            let reach = |w: &Waiting| CLOSE + WIDER * now.duration_since(w.since).as_secs_f64();
            let apart = |w: &Waiting| (w.skill - first.skill).abs();
            // Whoever has waited longer decides. Otherwise the last one to
            // come would have to wait as long as the first did.
            let fits = |w: &&&Waiting| w.version == first.version && apart(w) <= reach(first).max(reach(w));
            let mut group: Vec<&Waiting> = waiting.iter().filter(fits).copied().collect();
            group.sort_by(|a, b| {
                (a.account != first.account, apart(a))
                    .partial_cmp(&(b.account != first.account, apart(b)))
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
            (group.len() >= size).then(|| group[..size].iter().copied().cloned().collect())
        })
    }
}

/// Split a group into teams that are about as good as each other.
pub(super) fn teams(mut group: Vec<Waiting>, teams: usize) -> Vec<(u64, usize)> {
    group.sort_by(|a, b| b.skill.total_cmp(&a.skill));
    let team = |i: usize| {
        // There and back: 0 1 1 0 0 1.
        let (round, turn) = (i / teams, i % teams);
        if round.is_multiple_of(2) { turn } else { teams - 1 - turn }
    };
    group.iter().enumerate().map(|(i, w)| (w.account, team(i))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn queue(now: Instant, people: &[(u64, f64, u64)]) -> Queue {
        let waiting = people.iter().map(|&(account, skill, seconds)| Waiting {
            account,
            skill,
            version: "1".into(),
            since: now - Duration::from_secs(seconds),
            heard: now,
        });
        Queue { waiting: waiting.collect() }
    }

    fn accounts(group: Option<Vec<Waiting>>) -> Option<Vec<u64>> {
        group.map(|g| g.iter().map(|w| w.account).collect())
    }

    #[test]
    fn close_skills_first_and_wider_later() {
        let now = Instant::now() + Duration::from_secs(1000);
        let far = queue(now, &[(1, 8.0, 5), (2, 20.0, 3)]);
        assert_eq!(accounts(far.group(2, now)), None);
        let patient = queue(now, &[(1, 8.0, 40), (2, 20.0, 3)]);
        assert_eq!(accounts(patient.group(2, now)), Some(vec![1, 2]));
        let choice = queue(now, &[(1, 8.0, 40), (2, 12.0, 3), (3, 9.0, 1)]);
        assert_eq!(accounts(choice.group(2, now)), Some(vec![1, 3]));
        // The first can't be helped yet, but the others can.
        let others = queue(now, &[(1, 40.0, 5), (2, 9.0, 3), (3, 8.0, 1)]);
        assert_eq!(accounts(others.group(2, now)), Some(vec![2, 3]));
    }

    #[test]
    fn versions_and_people_who_left_dont_mix() {
        let now = Instant::now() + Duration::from_secs(1000);
        let mut queue = queue(now, &[(1, 8.0, 5), (2, 8.0, 5)]);
        queue.waiting[1].version = "2".into();
        assert_eq!(accounts(queue.group(2, now)), None);
        queue.ask(2, 8.0, "1", now);
        assert_eq!(accounts(queue.group(2, now)), Some(vec![1, 2]));
        queue.waiting[0].heard = now - SILENCE;
        assert_eq!(accounts(queue.group(2, now)), None);
        queue.ask(3, 8.0, "1", now);
        assert_eq!(queue.waiting.len(), 2);
    }

    #[test]
    fn teams_are_even() {
        let now = Instant::now() + Duration::from_secs(1000);
        let group = queue(now, &[(1, 1.0, 0), (2, 2.0, 0), (3, 3.0, 0), (4, 4.0, 0)]).waiting;
        assert_eq!(teams(group.clone(), 2), [(4, 0), (3, 1), (2, 1), (1, 0)]);
        assert_eq!(teams(group, 4), [(4, 0), (3, 1), (2, 2), (1, 3)]);
    }
}
