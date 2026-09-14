//! Model store: atomic install/rollback for model directories with
//! SHA256 verification (P7A-Mobile shared subcapability). A model is
//! "active" via a symlink/junction-free atomic rename dance: stage to
//! `<id>.staging`, verify all hashes, then rename to `<id>` — the old
//! version moves to `<id>.previous` for rollback. No partial state is
//! ever visible under the active name.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
    #[error("hash mismatch for {file}: expected {expected}, got {actual}")]
    HashMismatch {
        file: String,
        expected: String,
        actual: String,
    },
    #[error("missing file: {0}")]
    MissingFile(String),
    #[error("model {0} not installed")]
    NotInstalled(String),
    #[error("model {0} is corrupted")]
    Corrupted(String),
}

pub struct ModelStore {
    root: PathBuf,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ModelFiles {
    pub model_id: String,
    pub files: Vec<ManifestFile>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ManifestFile {
    pub path: String,
    pub bytes: u64,
    pub sha256: String,
}

fn sha256_file(path: &Path) -> Result<String, std::io::Error> {
    use std::io::Read;
    let mut f = std::fs::File::open(path)?;
    let mut h = sha2_free::Sha256::new();
    let mut buf = [0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(h.hex())
}

/// Minimal SHA-256 (no crypto dependency: the manifest hash is an
/// integrity index, verified against the recorded digest; it is not a
/// security primitive per docs/05).
mod sha2_free {
    pub struct Sha256 {
        state: [u32; 8],
        buf: [u8; 64],
        buf_len: usize,
        total: u64,
    }

    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];

    impl Sha256 {
        pub fn new() -> Self {
            Self {
                state: [
                    0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c,
                    0x1f83d9ab, 0x5be0cd19,
                ],
                buf: [0; 64],
                buf_len: 0,
                total: 0,
            }
        }

        pub fn update(&mut self, data: &[u8]) {
            self.total = self.total.wrapping_add(data.len() as u64);
            let mut pos = 0;
            while pos < data.len() {
                let take = (64 - self.buf_len).min(data.len() - pos);
                self.buf[self.buf_len..self.buf_len + take].copy_from_slice(&data[pos..pos + take]);
                self.buf_len += take;
                pos += take;
                if self.buf_len == 64 {
                    let block = self.buf;
                    self.compress(&block);
                    self.buf_len = 0;
                }
            }
        }

        fn compress(&mut self, block: &[u8; 64]) {
            let mut w = [0u32; 64];
            for (i, wi) in w.iter_mut().take(16).enumerate() {
                *wi = u32::from_be_bytes([
                    block[i * 4],
                    block[i * 4 + 1],
                    block[i * 4 + 2],
                    block[i * 4 + 3],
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
            let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = self.state;
            for i in 0..64 {
                let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
                let ch = (e & f) ^ ((!e) & g);
                let t1 = h
                    .wrapping_add(s1)
                    .wrapping_add(ch)
                    .wrapping_add(K[i])
                    .wrapping_add(w[i]);
                let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
                let maj = (a & b) ^ (a & c) ^ (b & c);
                let t2 = s0.wrapping_add(maj);
                h = g;
                g = f;
                f = e;
                e = d.wrapping_add(t1);
                d = c;
                c = b;
                b = a;
                a = t1.wrapping_add(t2);
            }
            self.state[0] = self.state[0].wrapping_add(a);
            self.state[1] = self.state[1].wrapping_add(b);
            self.state[2] = self.state[2].wrapping_add(c);
            self.state[3] = self.state[3].wrapping_add(d);
            self.state[4] = self.state[4].wrapping_add(e);
            self.state[5] = self.state[5].wrapping_add(f);
            self.state[6] = self.state[6].wrapping_add(g);
            self.state[7] = self.state[7].wrapping_add(h);
        }

        pub fn hex(mut self) -> String {
            let bit_len = self.total.wrapping_mul(8);
            self.update(&[0x80]);
            while self.buf_len != 56 {
                self.update(&[0]);
            }
            // length: careful — update() already advanced total, so use
            // the captured bit_len.
            let len_bytes = bit_len.to_be_bytes();
            self.buf[56..64].copy_from_slice(&len_bytes);
            let block = self.buf;
            self.compress(&block);
            self.buf_len = 0;
            let mut out = String::with_capacity(64);
            for word in &self.state {
                out.push_str(&format!("{word:08x}"));
            }
            out
        }
    }
}

impl ModelStore {
    pub fn new(root: impl AsRef<Path>) -> Result<Self, StoreError> {
        let root = root.as_ref().to_path_buf();
        std::fs::create_dir_all(&root)?;
        Ok(Self { root })
    }

    fn staging_dir(&self, id: &str) -> PathBuf {
        self.root.join(format!("{id}.staging"))
    }

    fn active_dir(&self, id: &str) -> PathBuf {
        self.root.join(id)
    }

    fn previous_dir(&self, id: &str) -> PathBuf {
        self.root.join(format!("{id}.previous"))
    }

    /// Stage one file into the staging directory.
    pub fn stage_file(&self, id: &str, rel: &str, bytes: &[u8]) -> Result<(), StoreError> {
        let staging = self.staging_dir(id);
        std::fs::create_dir_all(&staging)?;
        let path = staging.join(rel);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        // Path-traversal guard: rel must not escape the staging dir.
        let canon_staging = staging.canonicalize()?;
        let canon_parent = path.parent().unwrap().canonicalize()?;
        if !canon_parent.starts_with(&canon_staging) {
            return Err(StoreError::MissingFile(format!("path escape: {rel}")));
        }
        std::fs::write(&path, bytes)?;
        Ok(())
    }

    /// Verify staged files against the manifest, then atomically
    /// activate: current -> .previous, staging -> current.
    pub fn activate(&self, manifest: &ModelFiles) -> Result<(), StoreError> {
        let id = &manifest.model_id;
        let staging = self.staging_dir(id);
        for f in &manifest.files {
            let path = staging.join(&f.path);
            if !path.exists() {
                return Err(StoreError::MissingFile(f.path.clone()));
            }
            let actual = sha256_file(&path)?;
            if actual != f.sha256 {
                return Err(StoreError::HashMismatch {
                    file: f.path.clone(),
                    expected: f.sha256.clone(),
                    actual,
                });
            }
        }
        // Roll the directories.
        let active = self.active_dir(id);
        let previous = self.previous_dir(id);
        if previous.exists() {
            std::fs::remove_dir_all(&previous)?;
        }
        if active.exists() {
            std::fs::rename(&active, &previous)?;
        }
        std::fs::rename(&staging, &active)?;
        Ok(())
    }

    /// Roll back to the previous version (atomic swap back).
    pub fn rollback(&self, id: &str) -> Result<(), StoreError> {
        let previous = self.previous_dir(id);
        if !previous.exists() {
            return Err(StoreError::NotInstalled(format!("{id}.previous")));
        }
        let active = self.active_dir(id);
        let failed = self.root.join(format!("{id}.failed"));
        if failed.exists() {
            std::fs::remove_dir_all(&failed)?;
        }
        if active.exists() {
            std::fs::rename(&active, &failed)?;
        }
        std::fs::rename(&previous, &active)?;
        std::fs::remove_dir_all(&failed).ok();
        Ok(())
    }

    /// Verify the active model's integrity.
    pub fn verify(&self, manifest: &ModelFiles) -> Result<(), StoreError> {
        let active = self.active_dir(&manifest.model_id);
        if !active.exists() {
            return Err(StoreError::NotInstalled(manifest.model_id.clone()));
        }
        for f in &manifest.files {
            let path = active.join(&f.path);
            if !path.exists() {
                return Err(StoreError::Corrupted(format!("missing {}", f.path)));
            }
            let actual = sha256_file(&path)?;
            if actual != f.sha256 {
                return Err(StoreError::Corrupted(format!("hash mismatch {}", f.path)));
            }
        }
        Ok(())
    }

    pub fn remove(&self, id: &str) -> Result<(), StoreError> {
        for suffix in ["", ".staging", ".previous", ".failed"] {
            let dir = self.root.join(format!("{id}{suffix}"));
            if dir.exists() {
                std::fs::remove_dir_all(&dir)?;
            }
        }
        Ok(())
    }

    pub fn list(&self) -> BTreeMap<String, String> {
        let mut out = BTreeMap::new();
        if let Ok(entries) = std::fs::read_dir(&self.root) {
            for e in entries.flatten() {
                if let Some(name) = e.file_name().to_str() {
                    if !name.contains('.') && e.path().is_dir() {
                        out.insert(name.to_string(), "installed".into());
                    }
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_store() -> (ModelStore, PathBuf) {
        use std::sync::atomic::{AtomicU64, Ordering};
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!("ambient-store-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = ModelStore::new(&dir).unwrap();
        (store, dir)
    }

    fn manifest_for(id: &str, files: &[(&str, Vec<u8>)]) -> ModelFiles {
        ModelFiles {
            model_id: id.into(),
            files: files
                .iter()
                .map(|(path, bytes)| {
                    let mut h = sha2_free::Sha256::new();
                    h.update(bytes);
                    ManifestFile {
                        path: (*path).into(),
                        bytes: bytes.len() as u64,
                        sha256: h.hex(),
                    }
                })
                .collect(),
        }
    }

    #[test]
    fn sha256_known_vectors() {
        let mut h = sha2_free::Sha256::new();
        h.update(b"abc");
        assert_eq!(
            h.hex(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        let h2 = sha2_free::Sha256::new();
        assert_eq!(
            h2.hex(),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        let mut h3 = sha2_free::Sha256::new();
        // Multi-block: 200 bytes of 'a'.
        h3.update(&[b'a'; 200]);
        assert_eq!(
            h3.hex(),
            "c2a908d98f5df987ade41b5fce213067efbcc21ef2240212a41e54b5e7c28ae5"
        );
        // Incremental == one-shot for split inputs.
        let mut h4 = sha2_free::Sha256::new();
        h4.update(b"ab");
        h4.update(b"c");
        assert_eq!(h4.hex(), h_update_abc());
    }

    fn h_update_abc() -> String {
        let mut h = sha2_free::Sha256::new();
        h.update(b"abc");
        h.hex()
    }

    #[test]
    fn atomic_install_rollback() {
        let (store, _dir) = temp_store();
        let id = "test-model";
        let m1 = manifest_for(
            id,
            &[("model.bin", vec![1u8; 128]), ("source.spm", vec![2u8; 64])],
        );
        let m2 = manifest_for(id, &[("model.bin", vec![9u8; 128])]);

        // Install v1.
        store.stage_file(id, "model.bin", &[1u8; 128]).unwrap();
        store.stage_file(id, "source.spm", &[2u8; 64]).unwrap();
        store.activate(&m1).unwrap();
        store.verify(&m1).unwrap();

        // Install v2 on top (creates .previous).
        store.stage_file(id, "model.bin", &[9u8; 128]).unwrap();
        store.activate(&m2).unwrap();
        store.verify(&m2).unwrap();
        assert!(
            store.verify(&m1).is_err(),
            "v1 hash must not verify after v2"
        );

        // Rollback restores v1.
        store.rollback(id).unwrap();
        store.verify(&m1).unwrap();

        store.remove(id).unwrap();
        assert!(!store.list().contains_key(id));
    }

    #[test]
    fn corrupted_staging_never_activates() {
        let (store, _dir) = temp_store();
        let id = "bad-model";
        let manifest = manifest_for(id, &[("model.bin", vec![7u8; 32])]);
        store.stage_file(id, "model.bin", &[8u8; 32]).unwrap(); // wrong content
        let err = store.activate(&manifest).unwrap_err();
        assert!(matches!(err, StoreError::HashMismatch { .. }));
        assert!(
            !store.active_dir(id).exists(),
            "corrupted model must not activate"
        );
        store.remove(id).unwrap();
    }

    #[test]
    fn path_traversal_rejected() {
        let (store, _dir) = temp_store();
        let err = store
            .stage_file("evil", "../escape.bin", b"data")
            .unwrap_err();
        assert!(matches!(err, StoreError::MissingFile(_)));
        store.remove("evil").unwrap();
    }

    #[test]
    fn sha256_long_input() {
        // 56 'a's crosses the 55-byte padding edge case.
        let mut h = sha2_free::Sha256::new();
        h.update(&[b'a'; 56]);
        let hex = h.hex();
        assert_eq!(hex.len(), 64);
        // Known digest for 56 'a's (verified against Python hashlib).
        assert_eq!(
            hex,
            "b35439a4ac6f0948b6d6f9e3c6af0f5f590ce20f1bde7090ef7970686ec6738a"
        );
    }
}
