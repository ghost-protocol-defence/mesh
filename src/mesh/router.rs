use std::collections::{HashSet, VecDeque};
use std::sync::RwLock;

const DEDUP_CAPACITY: usize = 4096;

pub struct DedupCache {
    set: RwLock<HashSet<(u8, u32)>>,
    order: RwLock<VecDeque<(u8, u32)>>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum DedupResult {
    Accept,
    Drop,
}

impl DedupCache {
    pub fn new() -> Self {
        Self {
            set: RwLock::new(HashSet::with_capacity(DEDUP_CAPACITY)),
            order: RwLock::new(VecDeque::with_capacity(DEDUP_CAPACITY)),
        }
    }

    pub fn check(&self, src: u8, seq: u32) -> DedupResult {
        if self
            .set
            .read()
            .expect("lock poisoned")
            .contains(&(src, seq))
        {
            return DedupResult::Drop;
        }
        let mut set = self.set.write().expect("lock poisoned");
        let mut order = self.order.write().expect("lock poisoned");
        if set.len() >= DEDUP_CAPACITY {
            if let Some(oldest) = order.pop_front() {
                set.remove(&oldest);
            }
        }
        set.insert((src, seq));
        order.push_back((src, seq));
        DedupResult::Accept
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dedup_rejects_duplicate() {
        let cache = DedupCache::new();
        assert_eq!(cache.check(1, 42), DedupResult::Accept);
        assert_eq!(cache.check(1, 42), DedupResult::Drop);
    }

    #[test]
    fn dedup_allows_different_seq() {
        let cache = DedupCache::new();
        assert_eq!(cache.check(1, 42), DedupResult::Accept);
        assert_eq!(cache.check(1, 43), DedupResult::Accept);
    }

    #[test]
    fn dedup_allows_different_src() {
        let cache = DedupCache::new();
        assert_eq!(cache.check(1, 42), DedupResult::Accept);
        assert_eq!(cache.check(2, 42), DedupResult::Accept);
    }
}
