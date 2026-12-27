//! What a copy keeps, and what was cleared. No database, and nothing waits here.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use tokio::sync::Mutex;
use tokio::time::Instant;

use super::CacheStatus;

/// Kept answers are given only if the clears were read within this time. It is what a module can rely on.
const TRUST: Duration = Duration::from_secs(1);

/// No answer is given for longer. During an update, the old version of the program clears nothing that is new.
/// It also ends every mistake that a module makes with its tags.
const LONGEST_LIFE: Duration = Duration::from_secs(600);

/// An answer that takes longer to make is not kept.
const REMEMBER_CLEARS: Duration = Duration::from_secs(60);

/// About what an answer needs besides its texts.
const EXTRA: usize = 300;

/// So that a flood of clears cannot fill the memory.
const MOST_REMEMBERED: usize = 100_000;

/// Who holds it makes the answer.
pub(super) type Turn = Arc<Mutex<State>>;

/// What those who waited for a turn find.
#[derive(Default)]
pub(super) enum State {
    /// Nobody has finished, so the next one makes it.
    #[default]
    Open,
    /// It may not be kept, because it was cleared meanwhile or is too large. But while it is recent, it is as
    /// good as a kept one. Without this, those who wait would make it one after the other.
    Made(Moment, Arc<[u8]>),
    Failed,
}

/// A time by two clocks. The first one can stand still while the machine sleeps, and the second one can be set.
#[derive(Clone, Copy)]
pub(super) struct Moment(Instant, SystemTime);

impl Moment {
    pub(super) fn now() -> Self {
        Self(Instant::now(), SystemTime::now())
    }

    /// Can something that was read from the database at this time still be given?
    pub(super) fn is_recent(self) -> bool {
        self.is_within(TRUST)
    }

    fn is_within(self, time: Duration) -> bool {
        self.0.elapsed() <= time && self.1.elapsed().is_ok_and(|age| age <= time)
    }
}

pub(super) struct Store {
    limit: usize,
    size: usize,
    answers: HashMap<Arc<str>, Kept>,
    /// The names of the answers with each tag.
    by_tag: HashMap<Arc<str>, HashSet<Arc<str>>>,
    /// The names in the order in which somebody last asked for them.
    by_use: BTreeMap<u64, Arc<str>>,
    uses: u64,
    /// The answers that somebody makes now.
    turns: HashMap<Arc<str>, Turn>,
    looks: Looks,
    found: u64,
    made: u64,
}

struct Kept {
    /// When somebody began to make it.
    began: Moment,
    /// For how long it can be given since then.
    life: Duration,
    body: Arc<[u8]>,
    tags: Vec<Arc<str>>,
    size: usize,
    used: u64,
}

/// When this copy has read the clears, and what it found lately.
#[derive(Default)]
struct Looks {
    last: u64,
    /// When the last look began.
    began: Option<Moment>,
    /// The tags of the last minute, with the last look that found them.
    cleared: HashMap<Arc<str>, u64>,
    recent: VecDeque<(Instant, u64, Vec<Arc<str>>)>,
    /// Up to this look, it is not known any more what was cleared.
    forgotten: u64,
}

/// What a look has found.
pub(super) enum Cleared {
    Tags(Vec<String>),
    /// This copy may have missed something.
    Everything,
}

impl Store {
    pub(super) fn new(limit: usize) -> Self {
        Self {
            limit,
            size: 0,
            answers: HashMap::new(),
            by_tag: HashMap::new(),
            by_use: BTreeMap::new(),
            uses: 0,
            turns: HashMap::new(),
            looks: Looks::default(),
            found: 0,
            made: 0,
        }
    }

    pub(super) fn status(&self) -> CacheStatus {
        CacheStatus {
            works: self.looks.can_be_trusted(),
            answers: self.answers.len(),
            megabytes: self.size.div_ceil(1_000_000),
            found: self.found,
            made: self.made,
        }
    }

    pub(super) fn is_off(&self) -> bool {
        self.limit == 0
    }

    pub(super) fn count_made(&mut self) {
        self.made += 1;
    }

    pub(super) fn count_found(&mut self) {
        self.found += 1;
    }

    pub(super) fn find(&mut self, name: &str) -> Option<Arc<[u8]>> {
        if !self.looks.can_be_trusted() {
            return None;
        }
        let kept = self.answers.get(name)?;
        if !kept.began.is_within(kept.life) {
            self.remove(name);
            return None;
        }
        let kept = self.answers.get_mut(name)?;
        self.uses += 1;
        if let Some(name) = self.by_use.remove(&kept.used) {
            self.by_use.insert(self.uses, name);
        }
        kept.used = self.uses;
        self.found += 1;
        Some(Arc::clone(&kept.body))
    }

    /// `None` if nothing can be kept now, so nobody should wait.
    pub(super) fn take_turn(&mut self, name: &str) -> Option<Turn> {
        if self.is_off() || !self.looks.can_be_trusted() {
            return None;
        }
        if let Some(turn) = self.turns.get(name) {
            return Some(Arc::clone(turn));
        }
        let turn = Turn::default();
        self.turns.insert(name.into(), Arc::clone(&turn));
        Some(turn)
    }

    pub(super) fn leave(&mut self, name: &str, turn: &Turn) {
        // Only this one and the one in the list are left. Others are only made while the store is locked.
        if Arc::strong_count(turn) == 2 {
            self.end_turn(name, turn);
        }
    }

    /// Whoever comes now gets a new turn.
    pub(super) fn end_turn(&mut self, name: &str, turn: &Turn) {
        if self
            .turns
            .get(name)
            .is_some_and(|other| Arc::ptr_eq(other, turn))
        {
            self.turns.remove(name);
        }
    }

    /// Everything that this look found was saved before the next answer is begun.
    pub(super) fn last_look(&self) -> u64 {
        self.looks.last
    }

    /// The answer was begun at this moment, and `before` is the last look before it.
    pub(super) fn keep(
        &mut self,
        name: &str,
        body: &Arc<[u8]>,
        tags: Vec<String>,
        good_for: Option<Duration>,
        (began, before): (Moment, u64),
    ) {
        let texts: usize = tags.iter().map(String::len).sum();
        let size = EXTRA + body.len() + name.len() + 2 * texts + tags.len() * 50;
        if size > self.limit / 10 || self.looks.has_cleared(&tags, before) {
            return;
        }
        self.remove(name);
        while self.size + size > self.limit {
            let Some((_, oldest)) = self.by_use.first_key_value() else {
                break;
            };
            let oldest = Arc::clone(oldest);
            self.remove(&oldest);
        }
        let name: Arc<str> = name.into();
        let mut own = Vec::with_capacity(tags.len());
        for tag in tags {
            let tag = match self.by_tag.get_key_value(tag.as_str()) {
                Some((tag, _)) => Arc::clone(tag),
                None => tag.into(),
            };
            let names = self.by_tag.entry(Arc::clone(&tag)).or_default();
            if names.insert(Arc::clone(&name)) {
                own.push(tag);
            }
        }
        self.uses += 1;
        self.by_use.insert(self.uses, Arc::clone(&name));
        self.size += size;
        let kept = Kept {
            began,
            life: good_for.map_or(LONGEST_LIFE, |time| time.min(LONGEST_LIFE)),
            body: Arc::clone(body),
            tags: own,
            size,
            used: self.uses,
        };
        self.answers.insert(name, kept);
    }

    fn remove(&mut self, name: &str) {
        let Some(kept) = self.answers.remove(name) else {
            return;
        };
        self.size -= kept.size;
        self.by_use.remove(&kept.used);
        for tag in kept.tags {
            if let Some(names) = self.by_tag.get_mut(&tag) {
                names.remove(name);
                if names.is_empty() {
                    self.by_tag.remove(&tag);
                }
            }
        }
    }

    /// Takes in what a look has found that began at this time.
    pub(super) fn looked(&mut self, began: Moment, cleared: Cleared) {
        let looks = &mut self.looks;
        looks.last += 1;
        looks.began = Some(began);
        match cleared {
            Cleared::Everything => {
                looks.forgotten = looks.last;
                looks.cleared.clear();
                looks.recent.clear();
                self.answers.clear();
                self.by_tag.clear();
                self.by_use.clear();
                self.size = 0;
            }
            Cleared::Tags(tags) => {
                looks.forget_old(began.0);
                if tags.is_empty() {
                    return;
                }
                let tags: Vec<Arc<str>> = tags.into_iter().map(Into::into).collect();
                for tag in &tags {
                    looks.cleared.insert(Arc::clone(tag), looks.last);
                }
                let last = looks.last;
                looks.recent.push_back((began.0, last, tags.clone()));
                for tag in tags {
                    for name in self.by_tag.remove(&tag).unwrap_or_default() {
                        self.remove(&name);
                    }
                }
            }
        }
    }
}

impl Looks {
    fn can_be_trusted(&self) -> bool {
        self.began.is_some_and(Moment::is_recent)
    }

    /// Was one of these tags cleared after this look? Also true if that is not known any more.
    fn has_cleared(&self, tags: &[String], before: u64) -> bool {
        let later = |tag: &String| {
            self.cleared
                .get(tag.as_str())
                .is_some_and(|look| *look > before)
        };
        before < self.forgotten || tags.iter().any(later)
    }

    fn forget_old(&mut self, now: Instant) {
        while let Some((began, look, tags)) = self.recent.pop_front() {
            let is_new = now.duration_since(began) <= REMEMBER_CLEARS;
            if is_new && self.cleared.len() <= MOST_REMEMBERED {
                self.recent.push_front((began, look, tags));
                return;
            }
            self.forgotten = look;
            for tag in tags {
                if self.cleared.get(&tag) == Some(&look) {
                    self.cleared.remove(&tag);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

    use super::*;

    /// A store that has looked once.
    fn store(limit: usize) -> (Store, Moment) {
        let mut store = Store::new(limit);
        let start = Moment::now();
        store.looked(start, Cleared::Everything);
        (store, start)
    }

    fn keep(store: &mut Store, name: &str, tags: &[&str], before: u64) -> bool {
        let tags = tags.iter().map(|tag| (*tag).to_owned()).collect();
        store.keep(
            name,
            &vec![7; 1000].into(),
            tags,
            None,
            (Moment::now(), before),
        );
        store.answers.contains_key(name)
    }

    fn clear(store: &mut Store, at: Moment, seconds: u64, tags: &[&str]) {
        let at = Moment(at.0 + Duration::from_secs(seconds), at.1);
        let tags = tags.iter().map(|tag| (*tag).to_owned()).collect();
        store.looked(at, Cleared::Tags(tags));
    }

    #[test]
    fn it_remembers_what_was_cleared_while_an_answer_was_made() {
        let (mut store, start) = store(1_000_000);
        clear(&mut store, start, 1, &["a"]); // the second look
        clear(&mut store, start, 40, &["b"]);
        assert!(!keep(&mut store, "1", &["a"], 1));
        assert!(!keep(&mut store, "1", &["b"], 2));
        assert!(keep(&mut store, "1", &["c"], 1));
        assert!(keep(&mut store, "2", &["a"], 2));
        // Now the first clear is forgotten. So nothing from before it can be kept.
        clear(&mut store, start, 62, &[]);
        assert_eq!(store.looks.cleared.len(), 1);
        assert!(!keep(&mut store, "3", &["c"], 1));
        assert!(keep(&mut store, "3", &["c"], 2));
        assert!(!keep(&mut store, "4", &["b"], 2));
    }

    #[test]
    fn a_later_clear_of_the_same_tag_is_not_forgotten_with_the_first() {
        let (mut store, start) = store(1_000_000);
        clear(&mut store, start, 1, &["a"]);
        clear(&mut store, start, 40, &["a"]);
        clear(&mut store, start, 62, &[]);
        assert!(!keep(&mut store, "1", &["a"], 2));
        assert!(keep(&mut store, "1", &["a"], 3));
    }

    #[test]
    fn a_flood_of_clears_does_not_fill_the_memory() {
        let (mut store, start) = store(1_000_000);
        for look in 0..15 {
            let tags = (0..10_000).map(|n| format!("{look}:{n}")).collect();
            store.looked(start, Cleared::Tags(tags));
        }
        clear(&mut store, start, 1, &[]);
        assert!(store.looks.cleared.len() <= MOST_REMEMBERED);
        assert!(!keep(&mut store, "1", &["c"], 1));
        assert!(keep(&mut store, "1", &["c"], 15));
    }

    #[test]
    fn no_answer_lives_longer_than_ten_minutes() {
        let (mut store, _) = store(1_000_000);
        for (age, is_there) in [(590, true), (610, false)] {
            let began = Moment(Instant::now(), SystemTime::now() - Duration::from_secs(age));
            store.keep(
                "1",
                &vec![7; 1000].into(),
                vec!["a".to_owned()],
                None,
                (began, 1),
            );
            assert_eq!(store.find("1").is_some(), is_there);
            assert_eq!(store.answers.len(), usize::from(is_there));
        }
    }

    #[test]
    fn an_answer_ends_when_it_is_not_right_any_more() {
        let (mut store, _) = store(1_000_000);
        for (good_for, age, is_there) in [(60, 50, true), (60, 70, false), (9000, 610, false)] {
            let began = Moment(Instant::now(), SystemTime::now() - Duration::from_secs(age));
            let good_for = Some(Duration::from_secs(good_for));
            let tags = vec!["a".to_owned()];
            store.keep("1", &vec![7; 1000].into(), tags, good_for, (began, 1));
            assert_eq!(store.find("1").is_some(), is_there, "{good_for:?} {age}");
        }
    }

    #[test]
    fn a_turn_ends_when_all_have_left() {
        let (mut store, _) = store(1_000_000);
        let first = store.take_turn("1").unwrap();
        let second = store.take_turn("1").unwrap();
        assert!(Arc::ptr_eq(&first, &second));
        store.leave("1", &first);
        drop(first);
        assert_eq!(store.turns.len(), 1);
        // It is over, and somebody else begins a new one.
        store.end_turn("1", &second);
        let new = store.take_turn("1").unwrap();
        store.end_turn("1", &second);
        store.leave("1", &second);
        assert!(Arc::ptr_eq(&new, &store.turns["1"]));
        store.leave("1", &new);
        assert!(store.turns.is_empty());
    }

    /// After each of many random steps, all lists have the same answers.
    #[test]
    fn the_lists_agree() {
        let (mut store, start) = store(30_000);
        let mut state = 1_u64;
        let mut random = |below: u64| {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1);
            (state >> 33) % below
        };
        let (mut most, mut forgot) = (0, 0);
        for _ in 0..20_000 {
            let name = random(60).to_string();
            let tags: Vec<_> = (0..random(4)).map(|_| random(20).to_string()).collect();
            let before = store.last_look();
            match random(1000) {
                0 => {
                    store.looked(start, Cleared::Everything);
                    assert_eq!(store.size, 0);
                    forgot += 1;
                }
                1..200 => {
                    let is_gone =
                        |kept: &Kept| kept.tags.iter().any(|tag| tags.contains(&tag.to_string()));
                    let names =
                        |store: &Store| store.answers.keys().cloned().collect::<HashSet<_>>();
                    let mut left = names(&store);
                    left.retain(|name| !is_gone(&store.answers[name]));
                    store.looked(start, Cleared::Tags(tags));
                    assert_eq!(names(&store), left);
                }
                200..500 => {
                    store.find(&name);
                }
                _ => {
                    let body = vec![7; usize::try_from(random(2500)).unwrap()];
                    store.keep(&name, &body.into(), tags, None, (Moment::now(), before));
                }
            }
            most = most.max(store.answers.len());
            assert!(store.size <= store.limit);
            assert_eq!(
                store.size,
                store.answers.values().map(|kept| kept.size).sum::<usize>()
            );
            assert_eq!(store.by_use.len(), store.answers.len());
            for (name, kept) in &store.answers {
                assert_eq!(&store.by_use[&kept.used], name);
                assert!(kept.tags.iter().all(|tag| store.by_tag[tag].contains(name)));
            }
            let tags: usize = store.answers.values().map(|kept| kept.tags.len()).sum();
            assert_eq!(store.by_tag.values().map(HashSet::len).sum::<usize>(), tags);
            assert!(store.by_tag.values().all(|names| !names.is_empty()));
        }
        assert!(most > 10 && forgot > 5, "{most} {forgot}");
    }
}
