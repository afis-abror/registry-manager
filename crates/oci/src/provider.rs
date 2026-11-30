//! [`RegistryProvider`] over the OCI Distribution API, with zot's search
//! extension in front when the flavor is [`Flavor::Zot`].

use std::sync::Arc;

use async_trait::async_trait;
use registry::{
    Artifact, Capabilities, Page, Paged, Platform, Registry, RegistryError, RegistryProvider,
    RegistryResult, Repository, Tag,
};
use reqwest::header::{HeaderMap, CONTENT_TYPE, LINK};
use reqwest::Method;
use sha2::{Digest as _, Sha256};
use tokio::sync::Semaphore;
use tokio::task::JoinSet;

use crate::cache::key;
use crate::client::{Flavor, OciClient};
use crate::wire::{
    is_index, Catalog, Descriptor, ImageConfig, Manifest, ManifestInfo, TagList, MANIFEST_ACCEPT,
};
use crate::{CAPABILITIES, REGISTRY_ID};

const DEFAULT_PAGE_SIZE: u32 = 50;
const MAX_PAGE_SIZE: u32 = 100;
/// Manifests fetched at once while listing tags.
const PARALLEL: usize = 8;
/// Index entries read for sizes and the build time; real indexes hold a few.
const MAX_CHILDREN: usize = 8;

pub(crate) fn page_size(page: &Page) -> u32 {
    page.per_page
        .unwrap_or(DEFAULT_PAGE_SIZE)
        .clamp(1, MAX_PAGE_SIZE)
}

/// The `last` parameter of a `Link: <...>; rel="next"` header, which is the
/// cursor of the next page.
fn next_last(headers: &HeaderMap) -> Option<String> {
    let link = headers.get(LINK)?.to_str().ok()?;
    let target = link
        .split(',')
        .find(|l| l.contains("rel=\"next\"") || l.contains("rel=next"))?;
    let start = target.find('<')? + 1;
    let end = target.find('>')?;
    let href = target.get(start..end)?;
    let query = href.split_once('?')?.1;
    url::form_urlencoded::parse(query.as_bytes())
        .find(|(k, _)| k == "last")
        .map(|(_, v)| v.into_owned())
}

/// Repository names are lowercase path components (OCI distribution spec);
/// anything else is refused before it reaches a URL or a query.
pub(crate) fn check_name(name: &str) -> RegistryResult<()> {
    let ok = !name.is_empty()
        && name.split('/').all(|part| {
            // Each component starts and ends with a letter or digit, so `.`
            // and `..` never reach a URL path.
            part.starts_with(|c: char| c.is_ascii_lowercase() || c.is_ascii_digit())
                && part.ends_with(|c: char| c.is_ascii_lowercase() || c.is_ascii_digit())
                && part.chars().all(|c| {
                    c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '_' | '-')
                })
        });
    if ok {
        Ok(())
    } else {
        Err(RegistryError::BadRequest(format!(
            "`{name}` is not a valid repository name"
        )))
    }
}

pub(crate) fn pull_scope(name: &str) -> String {
    format!("repository:{name}:pull")
}

impl OciClient {
    fn check_registry(registry_id: &str) -> RegistryResult<()> {
        if registry_id == REGISTRY_ID {
            Ok(())
        } else {
            Err(RegistryError::NotFound(format!(
                "registry `{registry_id}` not found"
            )))
        }
    }

    fn registry(&self) -> Registry {
        Registry {
            id: REGISTRY_ID.to_owned(),
            name: self.host.clone(),
            urn: self.host.clone(),
            public: None,
            region: None,
            created_at: None,
            storage_used_bytes: None,
            storage_allowed_bytes: None,
            monthly_price: None,
            root_username: None,
        }
    }

    pub(crate) fn bare_repository(name: String) -> Repository {
        Repository {
            id: name.clone(),
            name,
            description: String::new(),
            created_at: None,
            updated_at: None,
            pull_count: None,
            artifact_count: None,
            archived: false,
        }
    }

    pub(crate) async fn catalog(&self, page: &Page) -> RegistryResult<Paged<Repository>> {
        let mut url = self.url(&["_catalog"]);
        {
            let mut q = url.query_pairs_mut();
            q.append_pair("n", &page_size(page).to_string());
            if let Some(last) = page.cursor.as_deref().filter(|c| !c.is_empty()) {
                q.append_pair("last", last);
            }
        }
        let (catalog, headers): (Catalog, _) =
            self.get_json(url, "registry:catalog:*", None).await?;
        Ok(Paged {
            items: catalog
                .repositories
                .unwrap_or_default()
                .into_iter()
                .map(Self::bare_repository)
                .collect(),
            total: None,
            next_cursor: next_last(&headers),
            prev_cursor: None,
        })
    }

    async fn manifest(&self, name: &str, reference: &str) -> RegistryResult<(String, Manifest)> {
        let reply = self
            .send(
                Method::GET,
                self.url(&[name, "manifests", reference]),
                &pull_scope(name),
                Some(MANIFEST_ACCEPT),
                None,
            )
            .await?;
        let digest = reply
            .headers
            .get("docker-content-digest")
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned)
            .unwrap_or_else(|| {
                let hex: String = Sha256::digest(&reply.body)
                    .iter()
                    .map(|b| format!("{b:02x}"))
                    .collect();
                format!("sha256:{hex}")
            });
        let mut manifest: Manifest = serde_json::from_slice(&reply.body)
            .map_err(|e| RegistryError::Upstream(format!("unexpected manifest: {e}")))?;
        if manifest.media_type.is_none() {
            manifest.media_type = reply
                .headers
                .get(CONTENT_TYPE)
                .and_then(|v| v.to_str().ok())
                .map(|v| v.split(';').next().unwrap_or(v).trim().to_owned());
        }
        Ok((digest, manifest))
    }

    async fn config(&self, name: &str, config: &Descriptor) -> RegistryResult<ImageConfig> {
        let (c, _) = self
            .get_json(
                self.url(&[name, "blobs", &config.digest]),
                &pull_scope(name),
                None,
            )
            .await?;
        Ok(c)
    }

    /// Size, platforms, and build time of a manifest; for an index, of the
    /// images it lists.
    async fn describe(&self, name: &str, manifest: &Manifest) -> RegistryResult<ManifestInfo> {
        let media_type = manifest.media_type.clone();
        if let Some(children) = manifest
            .manifests
            .as_ref()
            .filter(|_| media_type.as_deref().is_some_and(is_index) || manifest.config.is_none())
        {
            let mut size = 0;
            let mut created = None;
            let mut platforms = Vec::new();
            for child in children
                .iter()
                .filter(|c| c.runs_on().is_some())
                .take(MAX_CHILDREN)
            {
                let (_, image) = self.manifest(name, &child.digest).await?;
                let image_size = image.image_size();
                size += image_size;
                if let Some(p) = child.runs_on() {
                    platforms.push(Platform {
                        size_bytes: Some(image_size),
                        ..p
                    });
                }
                if created.is_none() {
                    if let Some(cfg) = image.image_config() {
                        created = self.config(name, cfg).await?.created;
                    }
                }
            }
            return Ok(ManifestInfo {
                media_type,
                size,
                platforms: Some(platforms),
                created,
            });
        }
        let size = manifest.image_size();
        let (created, platforms) = match manifest.image_config() {
            Some(cfg) => {
                let c = self.config(name, cfg).await?;
                let p = c.platform(size);
                (c.created, Some(p.into_iter().collect()))
            }
            // Helm charts, signatures, and other artifacts have no platform.
            None => (None, None),
        };
        Ok(ManifestInfo {
            media_type,
            size,
            platforms,
            created,
        })
    }

    /// Digest and details of `tag`. The digest is re-checked after a minute;
    /// details are fixed per digest and cached until the server restarts.
    async fn resolve(&self, name: &str, tag: &str) -> RegistryResult<(String, ManifestInfo)> {
        let base = self.base.as_str();
        let tag_key = key(&[base, name, tag]);
        if let Some(digest) = self.cache.tag(&tag_key).await {
            if let Some(info) = self.cache.details(&key(&[base, &digest])).await {
                return Ok((digest, info));
            }
        }
        let (digest, manifest) = self.manifest(name, tag).await?;
        let detail_key = key(&[base, &digest]);
        let info = match self.cache.details(&detail_key).await {
            Some(info) => info,
            None => {
                let info = self.describe(name, &manifest).await?;
                self.cache.put_details(detail_key, info.clone()).await;
                info
            }
        };
        self.cache.put_tag(tag_key, digest.clone()).await;
        Ok((digest, info))
    }

    pub(crate) async fn tags_page(
        &self,
        name: &str,
        page: &Page,
    ) -> RegistryResult<Paged<Artifact>> {
        check_name(name)?;
        let mut url = self.url(&[name, "tags", "list"]);
        {
            let mut q = url.query_pairs_mut();
            q.append_pair("n", &page_size(page).to_string());
            if let Some(last) = page.cursor.as_deref().filter(|c| !c.is_empty()) {
                q.append_pair("last", last);
            }
        }
        let (list, headers): (TagList, _) = self.get_json(url, &pull_scope(name), None).await?;
        let tags = list.tags.unwrap_or_default();

        let limit = Arc::new(Semaphore::new(PARALLEL));
        let mut set = JoinSet::new();
        for (i, tag) in tags.into_iter().enumerate() {
            let client = self.clone();
            let name = name.to_owned();
            let limit = limit.clone();
            set.spawn(async move {
                let _permit = limit.acquire_owned().await;
                (i, tag.clone(), client.resolve(&name, &tag).await)
            });
        }
        let mut resolved = Vec::new();
        while let Some(done) = set.join_next().await {
            let (i, tag, result) =
                done.map_err(|e| RegistryError::Transport(format!("tag lookup failed: {e}")))?;
            match result {
                Ok((digest, info)) => resolved.push((i, tag, digest, info)),
                // A tag deleted between the list and the manifest read.
                Err(RegistryError::NotFound(_)) => {}
                Err(e) => return Err(e),
            }
        }
        resolved.sort_by_key(|r| r.0);

        let mut items: Vec<Artifact> = Vec::new();
        for (_, tag, digest, info) in resolved {
            let tag = Tag {
                name: tag,
                immutable: false,
                pushed_at: None,
                pulled_at: None,
            };
            if let Some(a) = items.iter_mut().find(|a| a.digest == digest) {
                a.tags.push(tag);
            } else {
                items.push(Artifact {
                    digest,
                    kind: Some("IMAGE".into()),
                    media_type: info.media_type,
                    size_bytes: info.size,
                    tags: vec![tag],
                    pushed_at: info.created,
                    pulled_at: None,
                    platforms: info.platforms,
                });
            }
        }
        Ok(Paged {
            items,
            total: None,
            next_cursor: next_last(&headers),
            prev_cursor: None,
        })
    }

    pub(crate) async fn repository_exists(&self, name: &str) -> RegistryResult<Repository> {
        check_name(name)?;
        let mut url = self.url(&[name, "tags", "list"]);
        url.query_pairs_mut().append_pair("n", "1");
        let _: (TagList, _) = self.get_json(url, &pull_scope(name), None).await?;
        Ok(Self::bare_repository(name.to_owned()))
    }
}

#[async_trait]
impl RegistryProvider for OciClient {
    fn capabilities(&self) -> Capabilities {
        CAPABILITIES
    }

    async fn verify(&self) -> RegistryResult<()> {
        self.verify_login().await
    }

    async fn list_registries(&self, _page: &Page) -> RegistryResult<Paged<Registry>> {
        Ok(Paged {
            items: vec![self.registry()],
            total: Some(1),
            next_cursor: None,
            prev_cursor: None,
        })
    }

    async fn get_registry(&self, registry_id: &str) -> RegistryResult<Registry> {
        Self::check_registry(registry_id)?;
        Ok(self.registry())
    }

    async fn list_repositories(
        &self,
        registry_id: &str,
        page: &Page,
    ) -> RegistryResult<Paged<Repository>> {
        Self::check_registry(registry_id)?;
        if self.flavor == Flavor::Zot {
            if let Some(found) = self.zot_repositories(page).await? {
                return Ok(found);
            }
        }
        self.catalog(page).await
    }

    async fn get_repository(&self, registry_id: &str, image: &str) -> RegistryResult<Repository> {
        Self::check_registry(registry_id)?;
        check_name(image)?;
        if self.flavor == Flavor::Zot {
            if let Some(found) = self.zot_repository(image).await? {
                return Ok(found);
            }
        }
        self.repository_exists(image).await
    }

    async fn delete_repository(&self, _registry_id: &str, _image: &str) -> RegistryResult<()> {
        Err(RegistryError::Unsupported(
            "deleting a whole repository (the OCI Distribution API has no such call; delete its images instead)",
        ))
    }

    async fn list_artifacts(
        &self,
        registry_id: &str,
        image: &str,
        page: &Page,
    ) -> RegistryResult<Paged<Artifact>> {
        Self::check_registry(registry_id)?;
        check_name(image)?;
        if self.flavor == Flavor::Zot {
            if let Some(found) = self.zot_images(image, page).await? {
                return Ok(found);
            }
        }
        self.tags_page(image, page).await
    }

    async fn delete_artifact(
        &self,
        registry_id: &str,
        image: &str,
        digest: &str,
    ) -> RegistryResult<()> {
        Self::check_registry(registry_id)?;
        check_name(image)?;
        if !digest.starts_with("sha256:") || digest.len() != 71 {
            return Err(RegistryError::BadRequest(
                "an artifact is deleted by its sha256 digest".into(),
            ));
        }
        let result = self
            .send(
                Method::DELETE,
                self.url(&[image, "manifests", digest]),
                &format!("repository:{image}:delete"),
                None,
                None,
            )
            .await;
        match result {
            Ok(_) => {
                self.cache.forget_tags().await;
                Ok(())
            }
            Err(RegistryError::Unsupported(_)) => Err(RegistryError::Unsupported(
                "deleting images on this registry (deletes are turned off; for registry:2 set REGISTRY_STORAGE_DELETE_ENABLED=true)",
            )),
            Err(e) => Err(e),
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "tests may unwrap")]
mod tests {
    use super::*;
    use reqwest::header::HeaderValue;

    #[test]
    fn the_next_cursor_comes_from_the_link_header() {
        let mut h = HeaderMap::new();
        h.insert(
            LINK,
            HeaderValue::from_static("</v2/_catalog?last=team%2Fapp&n=50>; rel=\"next\""),
        );
        assert_eq!(next_last(&h).as_deref(), Some("team/app"));
        assert_eq!(next_last(&HeaderMap::new()), None);
    }

    #[test]
    fn repository_names_are_checked() {
        for ok in ["app", "team/app", "a.b_c-d/e1"] {
            assert!(check_name(ok).is_ok(), "{ok}");
        }
        for bad in ["", "App", "a//b", "a\"){x}", "../x/", "..", "a/./b", "-a"] {
            assert!(check_name(bad).is_err(), "{bad}");
        }
    }
}
