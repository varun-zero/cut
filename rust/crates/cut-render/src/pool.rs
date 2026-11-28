use std::collections::HashMap;

/// Cache key identifying a decoded/uploaded frame texture or surface.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TextureKey {
    pub asset_id: String,
    pub source_frame: u64,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PoolStats {
    pub current_bytes: usize,
    pub max_bytes: usize,
    pub entry_count: usize,
    pub hits: u64,
    pub misses: u64,
    pub evictions: u64,
}

struct PoolEntry<T> {
    value: T,
    bytes: usize,
    last_used: u64,
}

/// Bounded LRU texture/surface pool enforcing a strict memory budget.
pub struct BoundedTexturePool<T> {
    max_bytes: usize,
    current_bytes: usize,
    clock: u64,
    hits: u64,
    misses: u64,
    evictions: u64,
    entries: HashMap<TextureKey, PoolEntry<T>>,
}

impl<T> BoundedTexturePool<T> {
    pub fn new(max_bytes: usize) -> Self {
        Self {
            max_bytes: max_bytes.max(1),
            current_bytes: 0,
            clock: 0,
            hits: 0,
            misses: 0,
            evictions: 0,
            entries: HashMap::new(),
        }
    }

    pub fn get(&mut self, key: &TextureKey) -> Option<&T> {
        if let Some(entry) = self.entries.get_mut(key) {
            self.clock = self.clock.saturating_add(1);
            entry.last_used = self.clock;
            self.hits = self.hits.saturating_add(1);
            Some(&entry.value)
        } else {
            self.misses = self.misses.saturating_add(1);
            None
        }
    }

    /// Inserts a texture into the pool, evicting least-recently-used entries until the
    /// memory budget `max_bytes` is respected. Returns `false` if the single item exceeds `max_bytes`.
    pub fn insert(&mut self, key: TextureKey, bytes: usize, value: T) -> bool {
        if let Some(prev) = self.entries.remove(&key) {
            self.current_bytes = self.current_bytes.saturating_sub(prev.bytes);
        }

        if bytes > self.max_bytes {
            return false;
        }

        while self.current_bytes.saturating_add(bytes) > self.max_bytes {
            let oldest_key = self
                .entries
                .iter()
                .min_by_key(|(_, entry)| entry.last_used)
                .map(|(k, _)| k.clone());
            match oldest_key {
                Some(k) => {
                    if let Some(removed) = self.entries.remove(&k) {
                        self.current_bytes = self.current_bytes.saturating_sub(removed.bytes);
                        self.evictions = self.evictions.saturating_add(1);
                    }
                }
                None => break,
            }
        }

        self.clock = self.clock.saturating_add(1);
        self.current_bytes = self.current_bytes.saturating_add(bytes);
        self.entries.insert(
            key,
            PoolEntry {
                value,
                bytes,
                last_used: self.clock,
            },
        );
        true
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.current_bytes = 0;
    }

    pub fn stats(&self) -> PoolStats {
        PoolStats {
            current_bytes: self.current_bytes,
            max_bytes: self.max_bytes,
            entry_count: self.entries.len(),
            hits: self.hits,
            misses: self.misses,
            evictions: self.evictions,
        }
    }
}
