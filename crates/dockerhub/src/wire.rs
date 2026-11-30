//! JSON shapes of the Hub API, and their conversion to provider-neutral types.

use registry::{Artifact, Platform, Repository, Tag};
use serde::Deserialize;

/// `POST /v2/auth/token` response.
#[derive(Deserialize)]
pub(crate) struct AccessToken {
    pub access_token: String,
}

/// A page of results: `{count, next, previous, results}`.
#[derive(Deserialize)]
pub(crate) struct PageOf<T> {
    #[serde(default)]
    pub count: Option<u64>,
    #[serde(default)]
    pub next: Option<String>,
    #[serde(default = "Vec::new")]
    pub results: Vec<T>,
}

/// `repository_list_entry` and `repository_info`.
#[derive(Deserialize)]
pub(crate) struct WireRepository {
    pub name: String,
    #[serde(default)]
    pub namespace: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub pull_count: Option<u64>,
    #[serde(default)]
    pub last_updated: Option<String>,
    #[serde(default)]
    pub date_registered: Option<String>,
    /// `6` with `status_description: "archived"` for an archived repository.
    #[serde(default)]
    pub status: Option<i64>,
    #[serde(default)]
    pub status_description: Option<String>,
}

/// Docker Hub's status code for an archived repository.
const STATUS_ARCHIVED: i64 = 6;

impl WireRepository {
    pub(crate) fn into_repository(self, namespace: &str) -> Repository {
        let ns = if self.namespace.is_empty() {
            namespace
        } else {
            &self.namespace
        };
        Repository {
            name: format!("{ns}/{}", self.name),
            // Repository names have no '/', so the bare name is the URL segment.
            id: self.name,
            description: self.description.unwrap_or_default(),
            created_at: self.date_registered,
            updated_at: self.last_updated,
            pull_count: Some(self.pull_count.unwrap_or(0)),
            artifact_count: None,
            archived: self.status == Some(STATUS_ARCHIVED)
                || self
                    .status_description
                    .is_some_and(|s| s.eq_ignore_ascii_case("archived")),
        }
    }
}

/// `tag`. `digest` and `media_type` are not in the published schema but are
/// returned by the API; the first image's digest is the fallback.
#[derive(Deserialize)]
pub(crate) struct WireTag {
    pub name: String,
    #[serde(default)]
    pub digest: Option<String>,
    #[serde(default)]
    pub media_type: Option<String>,
    #[serde(default)]
    pub full_size: Option<u64>,
    #[serde(default)]
    pub images: Option<Vec<WireImage>>,
    #[serde(default)]
    pub tag_last_pushed: Option<String>,
    #[serde(default)]
    pub tag_last_pulled: Option<String>,
    #[serde(default)]
    pub last_updated: Option<String>,
}

/// One platform image of a tag.
#[derive(Default, Deserialize)]
pub(crate) struct WireImage {
    #[serde(default)]
    pub digest: Option<String>,
    #[serde(default)]
    pub os: Option<String>,
    #[serde(default)]
    pub architecture: Option<String>,
    #[serde(default)]
    pub variant: Option<String>,
    #[serde(default)]
    pub size: Option<u64>,
}

impl WireImage {
    /// `None` for buildx attestations (provenance, SBOM), which Docker Hub
    /// lists as `unknown/unknown`.
    fn platform(&self) -> Option<Platform> {
        let known = |s: &Option<String>| {
            s.as_deref()
                .map(str::trim)
                .filter(|v| !v.is_empty() && *v != "unknown")
                .map(str::to_owned)
        };
        Some(Platform {
            os: known(&self.os)?,
            architecture: known(&self.architecture)?,
            variant: known(&self.variant),
            size_bytes: self.size,
        })
    }
}

impl WireTag {
    fn digest(&self) -> Option<String> {
        self.digest.clone().filter(|d| !d.is_empty()).or_else(|| {
            self.images
                .as_deref()
                .and_then(|i| i.iter().find_map(|img| img.digest.clone()))
        })
    }
}

/// Group a page of tags into artifacts by digest, keeping first-seen order.
/// Tags without any digest become their own artifact keyed by tag name.
pub(crate) fn group_tags(tags: Vec<WireTag>) -> Vec<Artifact> {
    let mut out: Vec<Artifact> = Vec::new();
    for t in tags {
        let digest = t.digest().unwrap_or_else(|| format!("tag:{}", t.name));
        let pushed = t.tag_last_pushed.clone().or_else(|| t.last_updated.clone());
        let tag = Tag {
            name: t.name,
            immutable: false,
            pushed_at: pushed.clone(),
            pulled_at: t.tag_last_pulled.clone(),
        };
        if let Some(a) = out.iter_mut().find(|a| a.digest == digest) {
            a.tags.push(tag);
            a.pushed_at = latest(a.pushed_at.take(), pushed);
            a.pulled_at = latest(a.pulled_at.take(), t.tag_last_pulled);
        } else {
            let platforms = t
                .images
                .as_deref()
                .map(|imgs| imgs.iter().filter_map(WireImage::platform).collect());
            out.push(Artifact {
                digest,
                kind: Some("IMAGE".into()),
                media_type: t.media_type,
                size_bytes: t.full_size.unwrap_or(0),
                tags: vec![tag],
                pushed_at: pushed,
                pulled_at: t.tag_last_pulled,
                platforms,
            });
        }
    }
    out
}

/// RFC 3339 strings in UTC compare correctly as text.
fn latest(a: Option<String>, b: Option<String>) -> Option<String> {
    match (a, b) {
        (Some(a), Some(b)) => Some(if b > a { b } else { a }),
        (a, b) => a.or(b),
    }
}

/// Error bodies: `{"message": ...}`, `{"detail": ...}`, or `{"errinfo": ...}`.
#[derive(Deserialize)]
pub(crate) struct WireError {
    #[serde(default)]
    pub message: Option<String>,
    #[serde(default)]
    pub detail: Option<String>,
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "tests may unwrap")]
mod tests {
    use super::*;

    fn tag(name: &str, digest: Option<&str>, pushed: &str) -> WireTag {
        WireTag {
            name: name.into(),
            digest: digest.map(Into::into),
            media_type: None,
            full_size: Some(10),
            images: None,
            tag_last_pushed: Some(pushed.into()),
            tag_last_pulled: None,
            last_updated: None,
        }
    }

    #[test]
    fn tags_on_one_digest_become_one_artifact() {
        let a = group_tags(vec![
            tag("v1", Some("sha256:a"), "2026-01-01T00:00:00Z"),
            tag("latest", Some("sha256:a"), "2026-02-01T00:00:00Z"),
            tag("old", Some("sha256:b"), "2025-01-01T00:00:00Z"),
            tag("nodigest", None, "2025-01-01T00:00:00Z"),
        ]);
        assert_eq!(a.len(), 3);
        assert_eq!(a[0].tags.len(), 2);
        assert_eq!(a[0].pushed_at.as_deref(), Some("2026-02-01T00:00:00Z"));
        assert_eq!(a[2].digest, "tag:nodigest");
    }

    #[test]
    fn image_digest_is_the_fallback() {
        let mut t = tag("x", None, "2026-01-01T00:00:00Z");
        t.images = Some(vec![WireImage {
            digest: Some("sha256:img".into()),
            ..WireImage::default()
        }]);
        assert_eq!(group_tags(vec![t])[0].digest, "sha256:img");
    }

    #[test]
    fn platforms_skip_attestations() {
        let image = |os: &str, arch: &str, variant: Option<&str>| WireImage {
            os: Some(os.into()),
            architecture: Some(arch.into()),
            variant: variant.map(Into::into),
            size: Some(5),
            ..WireImage::default()
        };
        let mut t = tag("v1", Some("sha256:idx"), "2026-01-01T00:00:00Z");
        t.images = Some(vec![
            image("linux", "amd64", None),
            image("linux", "arm64", Some("v8")),
            image("unknown", "unknown", None),
        ]);
        let a = group_tags(vec![
            t,
            tag("bare", Some("sha256:x"), "2026-01-01T00:00:00Z"),
        ]);
        let p = a[0].platforms.as_ref().unwrap();
        assert_eq!(p.len(), 2);
        assert_eq!(
            (
                p[1].os.as_str(),
                p[1].architecture.as_str(),
                p[1].variant.as_deref()
            ),
            ("linux", "arm64", Some("v8"))
        );
        assert_eq!(a[1].platforms, None, "no images listed");
    }
}
