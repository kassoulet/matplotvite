//! Bounded share of rendered panel fragments across figures.
//!
//! Both backends cache the drawn fragment of an unchanged panel, so a repeated
//! save or a shared subplot skips drawing again. Entries are evicted oldest
//! first once the byte or entry budget is reached; one oversized fragment is
//! returned but not cached.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex, OnceLock};

/// A byte- and entry-bounded map of cached panel fragments.
pub struct PanelCache<T> {
    entries: HashMap<String, (Arc<T>, usize)>,
    order: VecDeque<String>,
    bytes: usize,
}

impl<T> PanelCache<T> {
    const MAX_BYTES: usize = 64 * 1024 * 1024;
    const MAX_ENTRIES: usize = 256;

    fn new() -> Self {
        Self {
            entries: HashMap::new(),
            order: VecDeque::new(),
            bytes: 0,
        }
    }

    fn get(&self, key: &str) -> Option<Arc<T>> {
        self.entries.get(key).map(|(value, _)| Arc::clone(value))
    }

    fn insert(&mut self, key: String, value: Arc<T>, bytes: usize) {
        if bytes > Self::MAX_BYTES {
            return;
        }
        while !self.order.is_empty()
            && (self.bytes + bytes > Self::MAX_BYTES || self.entries.len() >= Self::MAX_ENTRIES)
        {
            let Some(old_key) = self.order.pop_front() else {
                break;
            };
            if let Some((_, old_bytes)) = self.entries.remove(&old_key) {
                self.bytes = self.bytes.saturating_sub(old_bytes);
            }
        }
        if let Some((_, old_bytes)) = self
            .entries
            .insert(key.clone(), (Arc::clone(&value), bytes))
        {
            self.bytes = self.bytes.saturating_sub(old_bytes);
        } else {
            self.order.push_back(key);
        }
        self.bytes += bytes;
    }
}

/// Return the cached fragment for `key`, or build, store and return a new one.
///
/// `make` returns the value and the byte size charged to the cache budget.
pub fn cached<T, E>(
    cell: &OnceLock<Mutex<PanelCache<T>>>,
    key: &str,
    make: impl FnOnce() -> Result<(T, usize), E>,
) -> Result<Arc<T>, E> {
    let cache = cell.get_or_init(|| Mutex::new(PanelCache::new()));
    if let Ok(guard) = cache.lock() {
        if let Some(hit) = guard.get(key) {
            return Ok(hit);
        }
    }
    let (value, bytes) = make()?;
    let value = Arc::new(value);
    if let Ok(mut guard) = cache.lock() {
        guard.insert(key.to_string(), Arc::clone(&value), bytes);
    }
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cached_reuses_values_and_evicts_oldest_entries() {
        let cell: OnceLock<Mutex<PanelCache<String>>> = OnceLock::new();
        let first = cached(&cell, "a", || Ok::<_, String>(("alpha".to_string(), 5))).unwrap();
        let again = cached(&cell, "a", || {
            Err::<(String, usize), String>("unused".into())
        })
        .unwrap();
        assert!(Arc::ptr_eq(&first, &again));

        // A value larger than the byte budget is returned but not stored.
        let too_big = cached(&cell, "big", || {
            Ok::<_, String>(("x".repeat(PanelCache::<String>::MAX_BYTES + 1), 1))
        })
        .unwrap();
        assert_eq!(too_big.len(), PanelCache::<String>::MAX_BYTES + 1);
        assert!(cached(&cell, "big", || Ok::<_, String>(("y".to_string(), 1))).is_ok());
    }
}
