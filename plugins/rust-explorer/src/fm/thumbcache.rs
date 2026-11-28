//! The logic of the picture cache and of the queue of picture requests, with no window and no Windows in it (unit-tested below).
//!
//! * [`Lru`]: what the window keeps of the pictures it was given, under a budget in bytes. The oldest-used picture goes when the
//!   budget is passed, so a folder of thousands of photos keeps showing the ones in view; before this the window threw every new
//!   picture away once 600 were kept, and the rows scrolled to later stayed blank until the folder was listed again.
//! * [`Pending`]: the requests the worker has not done yet, newest burst first. A burst is what the window asked for since the
//!   worker last looked (a frame or a few), so after a fast scroll the worker does the rows in view now and not the ones that were
//!   in view a second ago; inside a burst the order of asking (top to bottom) stays.

use std::{
    cell::Cell,
    collections::{HashMap, VecDeque},
    path::{Path, PathBuf},
};

struct Entry<V> {
    v: V,
    bytes: usize,
    /// When it was last drawn or inserted (a counter, not a time).
    used: Cell<u64>,
}

/// A map of pictures by path that holds at most about `budget` bytes: when an insert passes it, the pictures used longest ago go.
/// Reading a picture (the window does it each time it draws it) makes it the newest, so what is in view is not what leaves.
pub struct Lru<V> {
    map: HashMap<PathBuf, Entry<V>>,
    bytes: usize,
    budget: usize,
    clock: Cell<u64>,
}

impl<V> Lru<V> {
    pub fn new(budget: usize) -> Self {
        Self { map: HashMap::new(), bytes: 0, budget, clock: Cell::new(0) }
    }

    fn stamp(&self) -> u64 {
        let t = self.clock.get() + 1;
        self.clock.set(t);
        t
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.map.len()
    }

    #[cfg(test)]
    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }

    /// The bytes the pictures count for now.
    #[cfg(test)]
    pub fn bytes(&self) -> usize {
        self.bytes
    }

    /// Whether there is a picture (asking does not make it newer: the window asks about rows it only wants to know of).
    pub fn contains_key(&self, p: &Path) -> bool {
        self.map.contains_key(p)
    }

    pub fn get(&self, p: &Path) -> Option<&V> {
        let e = self.map.get(p)?;
        e.used.set(self.stamp());
        Some(&e.v)
    }

    pub fn get_mut(&mut self, p: &Path) -> Option<&mut V> {
        let t = self.stamp();
        let e = self.map.get_mut(p)?;
        e.used.set(t);
        Some(&mut e.v)
    }

    pub fn clear(&mut self) {
        self.map.clear();
        self.bytes = 0;
    }

    /// Keeps `v` (counted as `bytes`) as the newest picture. Returns the paths that were dropped to stay in the budget, so the
    /// caller can ask for them again when they come into view. The picture just given is never one of them, even when it alone
    /// is bigger than the budget. Going down to nine tenths of the budget at once makes the scan for the oldest happen once per
    /// many inserts and not once per insert.
    pub fn insert(&mut self, p: PathBuf, v: V, bytes: usize) -> Vec<PathBuf> {
        let used = Cell::new(self.stamp());
        if let Some(old) = self.map.insert(p.clone(), Entry { v, bytes, used }) {
            self.bytes -= old.bytes;
        }
        self.bytes += bytes;
        let mut gone = Vec::new();
        if self.bytes <= self.budget {
            return gone;
        }
        let mut order: Vec<(u64, &PathBuf)> = self.map.iter().filter(|(k, _)| **k != p).map(|(k, e)| (e.used.get(), k)).collect();
        order.sort_unstable_by_key(|(t, _)| *t);
        let (mut left, target) = (self.bytes, self.budget / 10 * 9);
        for (_, k) in order {
            if left <= target {
                break;
            }
            left -= self.map[k].bytes;
            gone.push(k.clone());
        }
        for k in &gone {
            self.map.remove(k);
        }
        self.bytes = left;
        gone
    }
}

/// Requests waiting for the worker: the newest burst is served first, each burst in the order it was made.
pub struct Pending<T> {
    bursts: Vec<VecDeque<T>>,
}

impl<T> Default for Pending<T> {
    fn default() -> Self {
        Self { bursts: Vec::new() }
    }
}

impl<T> Pending<T> {
    /// A burst: what arrived since the worker last looked (in the order asked). An empty one is not kept.
    pub fn push_burst(&mut self, burst: impl IntoIterator<Item = T>) {
        let b: VecDeque<T> = burst.into_iter().collect();
        if !b.is_empty() {
            self.bursts.push(b);
        }
    }

    /// The next request to do: the first of the newest burst.
    pub fn pop(&mut self) -> Option<T> {
        let b = self.bursts.last_mut()?;
        let r = b.pop_front();
        if b.is_empty() {
            self.bursts.pop();
        }
        r
    }

    pub fn is_empty(&self) -> bool {
        self.bursts.is_empty()
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.bursts.iter().map(VecDeque::len).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(n: usize) -> PathBuf {
        PathBuf::from(format!(r"C:\pics\{n}.jpg"))
    }

    #[test]
    fn it_keeps_more_than_600_pictures_when_the_budget_allows() {
        // the old rule dropped every picture after the 600th: the 601st and the rest never showed
        let mut c = Lru::new(10_000 * 100);
        for n in 0..2000 {
            assert!(c.insert(p(n), n, 100).is_empty());
        }
        assert_eq!(c.len(), 2000);
        assert!(c.contains_key(&p(1999)));
    }

    #[test]
    fn the_oldest_used_goes_first_and_the_newest_stays() {
        let mut c = Lru::new(1000);
        for n in 0..10 {
            assert!(c.insert(p(n), n, 100).is_empty());
        }
        assert_eq!(c.bytes(), 1000);
        // 0 was drawn a moment ago, so 1 is now the oldest
        assert!(c.get(&p(0)).is_some());
        let gone = c.insert(p(10), 10, 100);
        // down to 900 at most: 1 and 2 leave (1100 - 200), 0 stays
        assert_eq!(gone, [p(1), p(2)]);
        assert!(c.contains_key(&p(0)) && c.contains_key(&p(10)));
        assert!(!c.contains_key(&p(1)) && !c.contains_key(&p(2)));
        assert_eq!(c.bytes(), 900);
        assert_eq!(c.len(), 9);
    }

    #[test]
    fn contains_key_does_not_make_a_picture_newer_but_get_and_get_mut_do() {
        let mut c = Lru::new(300);
        c.insert(p(0), 0, 100);
        c.insert(p(1), 1, 100);
        c.insert(p(2), 2, 100);
        assert!(c.contains_key(&p(0)));
        *c.get_mut(&p(1)).unwrap() += 10;
        let gone = c.insert(p(3), 3, 100);
        assert_eq!(gone[0], p(0), "only asking about 0 did not save it");
        assert!(c.contains_key(&p(1)));
        assert_eq!(c.get(&p(1)), Some(&11));
    }

    #[test]
    fn a_picture_bigger_than_the_budget_is_kept_alone() {
        let mut c = Lru::new(100);
        c.insert(p(0), 0, 40);
        let gone = c.insert(p(1), 1, 500);
        assert_eq!(gone, [p(0)]);
        assert!(c.contains_key(&p(1)));
        assert_eq!(c.len(), 1);
        // and it goes as soon as another comes
        let gone = c.insert(p(2), 2, 10);
        assert_eq!(gone, [p(1)]);
        assert_eq!(c.bytes(), 10);
    }

    #[test]
    fn replacing_a_picture_counts_its_bytes_once() {
        let mut c = Lru::new(1000);
        c.insert(p(0), 0, 300);
        c.insert(p(0), 1, 200);
        assert_eq!((c.len(), c.bytes()), (1, 200));
        assert_eq!(c.get(&p(0)), Some(&1));
        c.clear();
        assert_eq!((c.len(), c.bytes(), c.is_empty()), (0, 0, true));
    }

    #[test]
    fn scrolling_through_many_pictures_keeps_the_ones_in_view() {
        // 3000 photos of 100 bytes in a budget for 500; "in view" are the 20 last asked, drawn (read) between inserts
        let mut c = Lru::new(500 * 100);
        let mut dropped = 0;
        for n in 0..3000 {
            dropped += c.insert(p(n), n, 100).len();
            for v in n.saturating_sub(19)..=n {
                if c.contains_key(&p(v)) {
                    c.get(&p(v));
                }
            }
            assert!(c.bytes() <= 500 * 100);
            assert!(c.contains_key(&p(n)), "the newest is always there");
            for v in n.saturating_sub(19)..=n {
                assert!(c.contains_key(&p(v)), "{v} was in view when {n} came");
            }
        }
        assert_eq!(c.len() + dropped, 3000);
    }

    #[test]
    fn the_newest_burst_is_served_first_each_in_the_order_it_was_asked() {
        let mut q = Pending::default();
        q.push_burst([1, 2, 3]);
        q.push_burst([]);
        q.push_burst([4, 5]);
        assert_eq!(q.len(), 5);
        assert_eq!(q.pop(), Some(4));
        // a newer burst arrives while the worker is busy with 5: it goes before 5 and the old ones
        q.push_burst([6, 7]);
        let rest: Vec<_> = std::iter::from_fn(|| q.pop()).collect();
        assert_eq!(rest, [6, 7, 5, 1, 2, 3]);
        assert!(q.is_empty());
        assert_eq!(q.pop(), None);
    }
}
