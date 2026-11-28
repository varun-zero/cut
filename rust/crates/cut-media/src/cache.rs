//! Content-addressed deterministic render cache for frame and chunk digests.
//!
//! Uses a pure-Rust FIPS 180-4 SHA-256 implementation (`#![forbid(unsafe_code)]`) so frame and
//! chunk cache keys are cryptographically collision-resistant across processes and platforms.

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Pure-Rust FIPS 180-4 SHA-256 digest of `data` (32 bytes).
#[must_use]
pub fn sha256_bytes(data: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a_2f98,
        0x7137_4491,
        0xb5c0_fbcf,
        0xe9b5_dba5,
        0x3956_c25b,
        0x59f1_11f1,
        0x923f_82a4,
        0xab1c_5ed5,
        0xd807_aa98,
        0x1283_5b01,
        0x2431_85be,
        0x550c_7dc3,
        0x72be_5d74,
        0x80de_b1fe,
        0x9bdc_06a7,
        0xc19b_f174,
        0xe49b_69c1,
        0xefbe_4786,
        0x0fc1_9dc6,
        0x240c_a1cc,
        0x2de9_2c6f,
        0x4a74_84aa,
        0x5cb0_a9dc,
        0x76f9_88da,
        0x983e_5152,
        0xa831_c66d,
        0xb003_27c8,
        0xbf59_7fc7,
        0xc6e0_0bf3,
        0xd5a7_9147,
        0x06ca_6351,
        0x1429_2967,
        0x27b7_0a85,
        0x2e1b_2138,
        0x4d2c_6dfc,
        0x5338_0d13,
        0x650a_7354,
        0x766a_0abb,
        0x81c2_c92e,
        0x9272_2c85,
        0xa2bf_e8a1,
        0xa81a_664b,
        0xc24b_8b70,
        0xc76c_51a3,
        0xd192_e819,
        0xd699_0624,
        0xf40e_3585,
        0x106a_a070,
        0x19a4_c116,
        0x1e37_6c08,
        0x2748_774c,
        0x34b0_bcb5,
        0x391c_0cb3,
        0x4ed8_aa4a,
        0x5b9c_ca4f,
        0x682e_6ff3,
        0x748f_82ee,
        0x78a5_636f,
        0x84c8_7814,
        0x8cc7_0208,
        0x90be_fffa,
        0xa450_6ceb,
        0xbef9_a3f7,
        0xc671_78f2,
    ];

    let mut h: [u32; 8] = [
        0x6a09_e667,
        0xbb67_ae85,
        0x3c6e_f372,
        0xa54f_f53a,
        0x510e_527f,
        0x9b05_688c,
        0x1f83_d9ab,
        0x5be0_cd19,
    ];

    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut padded = Vec::with_capacity((data.len() + 9).div_ceil(64) * 64);
    padded.extend_from_slice(data);
    padded.push(0x80);
    while (padded.len() % 64) != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    let mut w = [0u32; 64];
    for chunk in padded.as_chunks::<64>().0 {
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }

        let mut a = h[0];
        let mut b = h[1];
        let mut c = h[2];
        let mut d = h[3];
        let mut e = h[4];
        let mut f = h[5];
        let mut g = h[6];
        let mut hh = h[7];

        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);

            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }

        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }

    let mut out = [0u8; 32];
    for (idx, word) in h.iter().enumerate() {
        out[idx * 4..idx * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

/// Lowercase hexadecimal SHA-256 digest string (64 chars).
#[must_use]
pub fn sha256_hex(data: &[u8]) -> String {
    let digest = sha256_bytes(data);
    let mut s = String::with_capacity(64);
    for b in digest {
        s.push_str(&format!("{b:02x}"));
    }
    s
}

/// Deterministic content-addressed cache key for a single rendered frame or render chunk.
#[must_use]
pub fn compute_frame_cache_key(
    scene_fingerprint: &str,
    frame_index: u64,
    width: u32,
    height: u32,
    scale_bits: u64,
) -> String {
    let mut material = Vec::with_capacity(scene_fingerprint.len() + 32);
    material.extend_from_slice(scene_fingerprint.as_bytes());
    material.push(b'|');
    material.extend_from_slice(&frame_index.to_le_bytes());
    material.extend_from_slice(&width.to_le_bytes());
    material.extend_from_slice(&height.to_le_bytes());
    material.extend_from_slice(&scale_bits.to_le_bytes());
    sha256_hex(&material)
}

/// Deterministic chunk cache key computed over an ordered list of frame hashes and codec config.
#[must_use]
pub fn compute_chunk_cache_key(frame_keys: &[String], encode_fingerprint: &str) -> String {
    let mut material = Vec::new();
    material.extend_from_slice(encode_fingerprint.as_bytes());
    for fk in frame_keys {
        material.push(b'\n');
        material.extend_from_slice(fk.as_bytes());
    }
    sha256_hex(&material)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RenderCacheStats {
    pub max_bytes: usize,
    pub used_bytes: usize,
    pub entries: usize,
    pub hits: u64,
    pub misses: u64,
    pub evictions: u64,
    pub disk_hits: u64,
}

struct CacheState {
    max_bytes: usize,
    used_bytes: usize,
    entries: HashMap<String, Vec<u8>>,
    lru: VecDeque<String>,
    hits: u64,
    misses: u64,
    evictions: u64,
    disk_hits: u64,
}

/// Thread-safe content-addressed frame/chunk render cache with optional disk backing.
pub struct RenderCache {
    state: Mutex<CacheState>,
    disk_dir: Option<PathBuf>,
}

impl RenderCache {
    /// Creates an in-memory bounded content-addressed cache.
    #[must_use]
    pub fn in_memory(max_bytes: usize) -> Self {
        Self {
            state: Mutex::new(CacheState {
                max_bytes: max_bytes.max(1024),
                used_bytes: 0,
                entries: HashMap::new(),
                lru: VecDeque::new(),
                hits: 0,
                misses: 0,
                evictions: 0,
                disk_hits: 0,
            }),
            disk_dir: None,
        }
    }

    /// Creates a cache with an optional on-disk content-addressed directory.
    pub fn with_disk_dir(max_bytes: usize, dir: impl Into<PathBuf>) -> std::io::Result<Self> {
        let dir = dir.into();
        std::fs::create_dir_all(&dir)?;
        Ok(Self {
            state: Mutex::new(CacheState {
                max_bytes: max_bytes.max(1024),
                used_bytes: 0,
                entries: HashMap::new(),
                lru: VecDeque::new(),
                hits: 0,
                misses: 0,
                evictions: 0,
                disk_hits: 0,
            }),
            disk_dir: Some(dir),
        })
    }

    fn disk_path(&self, key: &str) -> Option<PathBuf> {
        let dir = self.disk_dir.as_ref()?;
        // Confine strictly to hex cache keys so no traversal is ever possible.
        if key.is_empty() || !key.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        Some(dir.join(format!("{key}.bin")))
    }

    /// Retrieves cached bytes by content-addressed key, checking memory then optional disk store.
    pub fn get(&self, key: &str) -> Option<Vec<u8>> {
        {
            let mut guard = self.state.lock().expect("render cache lock poisoned");
            if let Some(bytes) = guard.entries.get(key).cloned() {
                if let Some(pos) = guard.lru.iter().position(|k| k == key) {
                    guard.lru.remove(pos);
                }
                guard.lru.push_back(key.to_string());
                guard.hits = guard.hits.saturating_add(1);
                return Some(bytes);
            }
        }

        if let Some(path) = self.disk_path(key) {
            if let Ok(bytes) = std::fs::read(&path) {
                let mut guard = self.state.lock().expect("render cache lock poisoned");
                guard.hits = guard.hits.saturating_add(1);
                guard.disk_hits = guard.disk_hits.saturating_add(1);
                insert_locked(&mut guard, key.to_string(), bytes.clone());
                return Some(bytes);
            }
        }

        let mut guard = self.state.lock().expect("render cache lock poisoned");
        guard.misses = guard.misses.saturating_add(1);
        None
    }

    /// Stores bytes under a content-addressed key in memory (and optional disk directory).
    pub fn insert(&self, key: String, bytes: Vec<u8>) {
        if let Some(path) = self.disk_path(&key) {
            let _ = std::fs::write(path, &bytes);
        }
        let mut guard = self.state.lock().expect("render cache lock poisoned");
        insert_locked(&mut guard, key, bytes);
    }

    /// Returns current cache telemetry.
    #[must_use]
    pub fn stats(&self) -> RenderCacheStats {
        let guard = self.state.lock().expect("render cache lock poisoned");
        RenderCacheStats {
            max_bytes: guard.max_bytes,
            used_bytes: guard.used_bytes,
            entries: guard.entries.len(),
            hits: guard.hits,
            misses: guard.misses,
            evictions: guard.evictions,
            disk_hits: guard.disk_hits,
        }
    }

    /// Returns the optional on-disk cache directory.
    #[must_use]
    pub fn disk_dir(&self) -> Option<&Path> {
        self.disk_dir.as_deref()
    }
}

fn insert_locked(state: &mut CacheState, key: String, bytes: Vec<u8>) {
    let size = bytes.len();
    if size > state.max_bytes {
        return;
    }
    if let Some(prev) = state.entries.remove(&key) {
        state.used_bytes = state.used_bytes.saturating_sub(prev.len());
        if let Some(pos) = state.lru.iter().position(|k| k == &key) {
            state.lru.remove(pos);
        }
    }
    while state.used_bytes.saturating_add(size) > state.max_bytes {
        let Some(oldest) = state.lru.pop_front() else {
            break;
        };
        if let Some(removed) = state.entries.remove(&oldest) {
            state.used_bytes = state.used_bytes.saturating_sub(removed.len());
            state.evictions = state.evictions.saturating_add(1);
        }
    }
    state.used_bytes = state.used_bytes.saturating_add(size);
    state.lru.push_back(key.clone());
    state.entries.insert(key, bytes);
}
