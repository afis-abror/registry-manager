//! State shared across requests: bearer tokens, which registries take Basic
//! auth up front, and manifest details by digest.

use std::collections::HashMap;
use std::time::Duration;

use sha2::{Digest, Sha256};
use tokio::sync::Mutex;
use tokio::time::Instant;

use crate::wire::ManifestInfo;

/// Most manifest details kept; the map is cleared when it grows past this.
const MAX_DETAILS: usize = 5000;
/// How long a tag's digest is trusted before it is looked up again.
pub(crate) const TAG_TTL: Duration = Duration::from_secs(60);

/// Caches one server shares across all OCI providers. Keys that involve
/// credentials are hashed, so no secret sits in clear as a key.
#[derive(Debug, Default)]
pub struct OciCache {
    tokens: Mutex<HashMap<String, (String, Instant)>>,
    basic: Mutex<HashMap<String, Instant>>,
    details: Mutex<HashMap<String, ManifestInfo>>,
    tags: Mutex<HashMap<String, (String, Instant)>>,
}

/// SHA-256 hex of the parts, NUL-separated.
pub(crate) fn key(parts: &[&str]) -> String {
    let mut h = Sha256::new();
    for p in parts {
        h.update(p.as_bytes());
        h.update([0]);
    }
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

impl OciCache {
    pub(crate) async fn token(&self, key: &str) -> Option<String> {
        let tokens = self.tokens.lock().await;
        tokens
            .get(key)
            .filter(|(_, until)| Instant::now() < *until)
            .map(|(t, _)| t.clone())
    }

    pub(crate) async fn put_token(&self, key: String, token: String, ttl: Duration) {
        let mut tokens = self.tokens.lock().await;
        tokens.retain(|_, (_, until)| Instant::now() < *until);
        tokens.insert(key, (token, Instant::now() + ttl));
    }

    pub(crate) async fn drop_token(&self, key: &str) {
        self.tokens.lock().await.remove(key);
    }

    /// Whether `server` answered with a Basic challenge within the last hour.
    pub(crate) async fn uses_basic(&self, server: &str) -> bool {
        self.basic
            .lock()
            .await
            .get(server)
            .is_some_and(|at| at.elapsed() < Duration::from_secs(3600))
    }

    pub(crate) async fn mark_basic(&self, server: &str) {
        self.basic
            .lock()
            .await
            .insert(server.to_owned(), Instant::now());
    }

    pub(crate) async fn details(&self, key: &str) -> Option<ManifestInfo> {
        self.details.lock().await.get(key).cloned()
    }

    pub(crate) async fn put_details(&self, key: String, info: ManifestInfo) {
        let mut details = self.details.lock().await;
        if details.len() >= MAX_DETAILS {
            details.clear();
        }
        details.insert(key, info);
    }

    pub(crate) async fn tag(&self, key: &str) -> Option<String> {
        self.tags
            .lock()
            .await
            .get(key)
            .filter(|(_, at)| at.elapsed() < TAG_TTL)
            .map(|(d, _)| d.clone())
    }

    pub(crate) async fn put_tag(&self, key: String, digest: String) {
        let mut tags = self.tags.lock().await;
        if tags.len() >= MAX_DETAILS {
            tags.clear();
        }
        tags.insert(key, (digest, Instant::now()));
    }

    /// Forget a deleted digest's tags so the next listing asks again.
    pub(crate) async fn forget_tags(&self) {
        self.tags.lock().await.clear();
    }
}
