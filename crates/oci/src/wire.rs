//! JSON shapes of the OCI Distribution API, image manifests, and configs.

use std::collections::HashMap;

use registry::Platform;
use serde::Deserialize;

/// Media types a manifest request accepts, most specific first.
pub(crate) const MANIFEST_ACCEPT: &str = "application/vnd.oci.image.index.v1+json, \
application/vnd.docker.distribution.manifest.list.v2+json, \
application/vnd.oci.image.manifest.v1+json, \
application/vnd.docker.distribution.manifest.v2+json";

const OCI_INDEX: &str = "application/vnd.oci.image.index.v1+json";
const DOCKER_LIST: &str = "application/vnd.docker.distribution.manifest.list.v2+json";
const OCI_CONFIG: &str = "application/vnd.oci.image.config.v1+json";
const DOCKER_CONFIG: &str = "application/vnd.docker.container.image.v1+json";

/// Whether `media_type` names an image index or manifest list.
pub(crate) fn is_index(media_type: &str) -> bool {
    media_type == OCI_INDEX || media_type == DOCKER_LIST
}

/// `GET /v2/_catalog`.
#[derive(Deserialize)]
pub(crate) struct Catalog {
    #[serde(default)]
    pub repositories: Option<Vec<String>>,
}

/// `GET /v2/<name>/tags/list`.
#[derive(Deserialize)]
pub(crate) struct TagList {
    #[serde(default)]
    pub tags: Option<Vec<String>>,
}

/// A content descriptor inside a manifest or index.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Descriptor {
    #[serde(default)]
    pub media_type: Option<String>,
    pub digest: String,
    #[serde(default)]
    pub size: u64,
    #[serde(default)]
    pub platform: Option<WirePlatform>,
    #[serde(default)]
    pub annotations: Option<HashMap<String, String>>,
}

impl Descriptor {
    /// buildx stores provenance and SBOMs as index entries for
    /// `unknown/unknown`, marked with this annotation.
    pub(crate) fn is_attestation(&self) -> bool {
        self.annotations
            .as_ref()
            .and_then(|a| a.get("vnd.docker.reference.type"))
            .is_some_and(|t| t == "attestation-manifest")
    }

    /// The platform this entry runs on, `None` for attestations and
    /// `unknown` entries.
    pub(crate) fn runs_on(&self) -> Option<Platform> {
        if self.is_attestation() {
            return None;
        }
        self.platform.as_ref().and_then(WirePlatform::known)
    }
}

/// `platform` in an index entry.
#[derive(Debug, Clone, Deserialize)]
pub(crate) struct WirePlatform {
    #[serde(default)]
    pub os: String,
    #[serde(default)]
    pub architecture: String,
    #[serde(default)]
    pub variant: Option<String>,
}

impl WirePlatform {
    fn known(&self) -> Option<Platform> {
        let real = |s: &str| !s.is_empty() && s != "unknown";
        (real(&self.os) && real(&self.architecture)).then(|| Platform {
            os: self.os.clone(),
            architecture: self.architecture.clone(),
            variant: self.variant.clone().filter(|v| !v.is_empty()),
            size_bytes: None,
        })
    }
}

/// An image manifest or an index; which fields are set tells them apart.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Manifest {
    #[serde(default)]
    pub media_type: Option<String>,
    #[serde(default)]
    pub config: Option<Descriptor>,
    #[serde(default)]
    pub layers: Option<Vec<Descriptor>>,
    #[serde(default)]
    pub manifests: Option<Vec<Descriptor>>,
}

impl Manifest {
    /// Config plus layers: what a pull of this image downloads, compressed.
    pub(crate) fn image_size(&self) -> u64 {
        let config = self.config.as_ref().map_or(0, |c| c.size);
        let layers: u64 = self.layers.iter().flatten().map(|l| l.size).sum();
        config + layers
    }

    /// The config blob, when it is a container image config (not, say, a
    /// Helm chart or signature).
    pub(crate) fn image_config(&self) -> Option<&Descriptor> {
        self.config.as_ref().filter(|c| {
            c.media_type
                .as_deref()
                .is_some_and(|m| m == OCI_CONFIG || m == DOCKER_CONFIG)
        })
    }
}

/// The parts of an image config blob shown in the UI.
#[derive(Debug, Deserialize)]
pub(crate) struct ImageConfig {
    #[serde(default)]
    pub created: Option<String>,
    #[serde(default)]
    pub os: Option<String>,
    #[serde(default)]
    pub architecture: Option<String>,
    #[serde(default)]
    pub variant: Option<String>,
}

impl ImageConfig {
    pub(crate) fn platform(&self, size: u64) -> Option<Platform> {
        let wire = WirePlatform {
            os: self.os.clone().unwrap_or_default(),
            architecture: self.architecture.clone().unwrap_or_default(),
            variant: self.variant.clone(),
        };
        wire.known().map(|p| Platform {
            size_bytes: Some(size),
            ..p
        })
    }
}

/// What a manifest digest resolves to. A digest names fixed content, so
/// this is cached by digest for as long as the server runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ManifestInfo {
    pub media_type: Option<String>,
    pub size: u64,
    pub platforms: Option<Vec<Platform>>,
    /// The image's build time (`created` in its config): the Distribution
    /// API records no push time.
    pub created: Option<String>,
}

/// `{"errors": [{"code": ..., "message": ...}]}`.
#[derive(Deserialize)]
pub(crate) struct ErrorBody {
    #[serde(default)]
    pub errors: Vec<ErrorEntry>,
}

#[derive(Deserialize)]
pub(crate) struct ErrorEntry {
    #[serde(default)]
    pub code: String,
    #[serde(default)]
    pub message: String,
}

/// Token endpoint response; registries use either field name.
#[derive(Deserialize)]
pub(crate) struct TokenResponse {
    #[serde(default)]
    pub token: Option<String>,
    #[serde(default)]
    pub access_token: Option<String>,
    #[serde(default)]
    pub expires_in: Option<u64>,
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "tests may unwrap")]
mod tests {
    use super::*;

    #[test]
    fn an_index_lists_real_platforms_only() {
        let index: Manifest = serde_json::from_value(serde_json::json!({
            "mediaType": OCI_INDEX,
            "manifests": [
                {"digest": "sha256:a", "size": 1, "platform": {"os": "linux", "architecture": "amd64"}},
                {"digest": "sha256:b", "size": 1, "platform": {"os": "linux", "architecture": "arm64", "variant": "v8"}},
                {"digest": "sha256:c", "size": 1, "platform": {"os": "unknown", "architecture": "unknown"},
                 "annotations": {"vnd.docker.reference.type": "attestation-manifest"}}
            ]
        }))
        .unwrap();
        let p: Vec<_> = index
            .manifests
            .unwrap()
            .iter()
            .filter_map(Descriptor::runs_on)
            .collect();
        assert_eq!(p.len(), 2);
        assert_eq!(p[1].variant.as_deref(), Some("v8"));
    }

    #[test]
    fn image_size_is_config_plus_layers() {
        let m: Manifest = serde_json::from_value(serde_json::json!({
            "config": {"mediaType": OCI_CONFIG, "digest": "sha256:c", "size": 10},
            "layers": [{"digest": "sha256:l1", "size": 100}, {"digest": "sha256:l2", "size": 5}]
        }))
        .unwrap();
        assert_eq!(m.image_size(), 115);
        assert!(m.image_config().is_some());
    }
}
