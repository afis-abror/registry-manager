//! zot's search extension: `POST /v2/_zot/ext/search` with a GraphQL query.
//! Each call returns `Ok(None)` when the extension is not there (a build
//! without it, or `extensions.search` off), and the caller falls back to the
//! plain Distribution API.

use registry::{Artifact, Page, Paged, Platform, RegistryError, RegistryResult, Repository, Tag};
use reqwest::Method;
use serde::de::DeserializeOwned;
use serde::Deserialize;

use crate::client::OciClient;
use crate::provider::{check_name, page_size};

/// zot reports "never" as a zero time: Go's (`0001-01-01`) or, for
/// `LastPullTimestamp`, the Unix epoch.
fn when(t: Option<String>) -> Option<String> {
    t.filter(|t| {
        !t.is_empty() && !t.starts_with("0001-01-01") && !t.starts_with("1970-01-01T00:00:00Z")
    })
}

/// zot puts the variant in `Arch` (`arm64/v8`, `arm/v7`).
fn split_arch(arch: &str) -> (String, Option<String>) {
    match arch.split_once('/') {
        Some((a, v)) if !v.is_empty() => (a.to_owned(), Some(v.to_owned())),
        _ => (arch.trim_end_matches('/').to_owned(), None),
    }
}

fn size(s: Option<&str>) -> u64 {
    s.and_then(|s| s.parse().ok()).unwrap_or(0)
}

/// The item offset a cursor names; zot pages by `limit` and `offset`.
fn offset(page: &Page) -> u32 {
    page.cursor
        .as_deref()
        .and_then(|c| c.parse().ok())
        .unwrap_or(0)
}

fn cursors(
    offset: u32,
    limit: u32,
    total: Option<u64>,
    got: usize,
) -> (Option<String>, Option<String>) {
    let end = u64::from(offset) + got as u64;
    let more = total.map_or(got as u32 == limit, |t| end < t);
    let next = (more && got > 0).then(|| end.to_string());
    let prev = (offset > 0).then(|| offset.saturating_sub(limit).to_string());
    (next, prev)
}

#[derive(Deserialize)]
struct Response<T> {
    data: Option<T>,
    #[serde(default)]
    errors: Vec<GraphError>,
}

#[derive(Deserialize)]
struct GraphError {
    #[serde(default)]
    message: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct PageInfo {
    total_count: Option<u64>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct RepoList {
    page: Option<PageInfo>,
    #[serde(default)]
    results: Vec<RepoSummary>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct RepoSummary {
    name: String,
    last_updated: Option<String>,
    download_count: Option<u64>,
    newest_image: Option<NewestImage>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct NewestImage {
    description: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct ImageList {
    page: Option<PageInfo>,
    #[serde(default)]
    results: Vec<ImageSummary>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct ImageSummary {
    tag: Option<String>,
    digest: Option<String>,
    media_type: Option<String>,
    size: Option<String>,
    push_timestamp: Option<String>,
    last_pull_timestamp: Option<String>,
    last_updated: Option<String>,
    #[serde(default)]
    manifests: Vec<ManifestSummary>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct ManifestSummary {
    size: Option<String>,
    platform: Option<ZotPlatform>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct ZotPlatform {
    os: Option<String>,
    arch: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct RepoInfo {
    summary: Option<RepoSummary>,
    #[serde(default)]
    images: Vec<DigestOnly>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct DigestOnly {
    digest: Option<String>,
}

#[derive(Deserialize)]
struct RepoListData {
    #[serde(rename = "RepoListWithNewestImage")]
    list: RepoList,
}

#[derive(Deserialize)]
struct ImageListData {
    #[serde(rename = "ImageList")]
    list: ImageList,
}

#[derive(Deserialize)]
struct RepoInfoData {
    #[serde(rename = "ExpandedRepoInfo")]
    info: RepoInfo,
}

fn repository(r: RepoSummary, artifact_count: Option<u64>) -> Repository {
    Repository {
        id: r.name.clone(),
        name: r.name,
        description: r
            .newest_image
            .and_then(|i| i.description)
            .unwrap_or_default(),
        created_at: None,
        updated_at: when(r.last_updated),
        pull_count: r.download_count,
        artifact_count,
        archived: false,
    }
}

impl OciClient {
    /// Run a search query; `None` when the extension is missing.
    async fn search<T: DeserializeOwned>(&self, query: &str) -> RegistryResult<Option<T>> {
        let body = serde_json::json!({ "query": query });
        let reply = match self
            .send(
                Method::POST,
                self.url(&["_zot", "ext", "search"]),
                "",
                None,
                Some(&body),
            )
            .await
        {
            Ok(r) => r,
            Err(RegistryError::NotFound(_) | RegistryError::Unsupported(_)) => return Ok(None),
            Err(e) => return Err(e),
        };
        let resp: Response<T> = serde_json::from_slice(&reply.body)
            .map_err(|e| RegistryError::Upstream(format!("unexpected zot search response: {e}")))?;
        match (resp.data, resp.errors.into_iter().next()) {
            (Some(data), None) => Ok(Some(data)),
            (_, Some(err)) if err.message.to_ascii_lowercase().contains("not found") => {
                Err(RegistryError::NotFound(err.message))
            }
            (_, Some(err)) => Err(RegistryError::Upstream(format!(
                "zot search: {}",
                err.message
            ))),
            (None, None) => Err(RegistryError::Upstream(
                "zot search returned nothing".into(),
            )),
        }
    }

    pub(crate) async fn zot_repositories(
        &self,
        page: &Page,
    ) -> RegistryResult<Option<Paged<Repository>>> {
        let (limit, offset) = (page_size(page), offset(page));
        let query = format!(
            "{{ RepoListWithNewestImage(requestedPage: {{limit: {limit}, offset: {offset}, sortBy: UPDATE_TIME}}) \
             {{ Page {{ TotalCount }} Results {{ Name LastUpdated DownloadCount NewestImage {{ Description }} }} }} }}"
        );
        let Some(data) = self.search::<RepoListData>(&query).await? else {
            return Ok(None);
        };
        let total = data.list.page.and_then(|p| p.total_count);
        let got = data.list.results.len();
        let (next_cursor, prev_cursor) = cursors(offset, limit, total, got);
        Ok(Some(Paged {
            items: data
                .list
                .results
                .into_iter()
                .map(|r| repository(r, None))
                .collect(),
            total,
            next_cursor,
            prev_cursor,
        }))
    }

    pub(crate) async fn zot_repository(&self, name: &str) -> RegistryResult<Option<Repository>> {
        check_name(name)?;
        let query = format!(
            "{{ ExpandedRepoInfo(repo: \"{name}\") \
             {{ Summary {{ Name LastUpdated DownloadCount NewestImage {{ Description }} }} Images {{ Digest }} }} }}"
        );
        let Some(data) = self.search::<RepoInfoData>(&query).await? else {
            return Ok(None);
        };
        let Some(summary) = data.info.summary.filter(|s| !s.name.is_empty()) else {
            return Err(RegistryError::NotFound(format!(
                "repository `{name}` not found"
            )));
        };
        let mut digests: Vec<String> = data
            .info
            .images
            .into_iter()
            .filter_map(|i| i.digest)
            .collect();
        digests.sort();
        digests.dedup();
        Ok(Some(repository(summary, Some(digests.len() as u64))))
    }

    pub(crate) async fn zot_images(
        &self,
        name: &str,
        page: &Page,
    ) -> RegistryResult<Option<Paged<Artifact>>> {
        check_name(name)?;
        let (limit, offset) = (page_size(page), offset(page));
        let query = format!(
            "{{ ImageList(repo: \"{name}\", requestedPage: {{limit: {limit}, offset: {offset}, sortBy: UPDATE_TIME}}) \
             {{ Page {{ TotalCount }} Results {{ Tag Digest MediaType Size PushTimestamp LastPullTimestamp LastUpdated \
             Manifests {{ Size Platform {{ Os Arch }} }} }} }} }}"
        );
        let Some(data) = self.search::<ImageListData>(&query).await? else {
            return Ok(None);
        };
        let total = data.list.page.and_then(|p| p.total_count);
        let got = data.list.results.len();
        let (next_cursor, prev_cursor) = cursors(offset, limit, total, got);

        let mut items: Vec<Artifact> = Vec::new();
        for img in data.list.results {
            let Some(digest) = img.digest.filter(|d| !d.is_empty()) else {
                continue;
            };
            let pushed = when(img.push_timestamp).or_else(|| when(img.last_updated));
            let pulled = when(img.last_pull_timestamp);
            let tag = Tag {
                name: img.tag.unwrap_or_default(),
                immutable: false,
                pushed_at: pushed.clone(),
                pulled_at: pulled.clone(),
            };
            if let Some(a) = items.iter_mut().find(|a| a.digest == digest) {
                a.tags.push(tag);
                continue;
            }
            let platforms: Vec<Platform> = img
                .manifests
                .iter()
                .filter_map(|m| {
                    let p = m.platform.as_ref()?;
                    let os = p.os.clone().filter(|o| !o.is_empty() && o != "unknown")?;
                    let arch = p
                        .arch
                        .as_deref()
                        .filter(|a| !a.is_empty() && *a != "unknown")?;
                    let (architecture, variant) = split_arch(arch);
                    Some(Platform {
                        os,
                        architecture,
                        variant,
                        size_bytes: Some(size(m.size.as_deref())),
                    })
                })
                .collect();
            items.push(Artifact {
                digest,
                kind: Some("IMAGE".into()),
                media_type: img.media_type,
                // zot's index size counts attestations too; the platforms'
                // sum matches what the Distribution API flavor reports.
                size_bytes: if platforms.is_empty() {
                    size(img.size.as_deref())
                } else {
                    platforms.iter().filter_map(|p| p.size_bytes).sum()
                },
                tags: vec![tag],
                pushed_at: pushed,
                pulled_at: pulled,
                platforms: Some(platforms),
            });
        }
        // Tags stay on zot's page, so a total of artifacts is not known.
        let _ = total;
        Ok(Some(Paged {
            items,
            total: None,
            next_cursor,
            prev_cursor,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_times_mean_never() {
        assert_eq!(when(Some("0001-01-01T00:00:00Z".into())), None);
        assert_eq!(when(Some("1970-01-01T00:00:00Z".into())), None);
        assert_eq!(
            when(Some("2026-11-30T10:00:00Z".into())).as_deref(),
            Some("2026-11-30T10:00:00Z")
        );
    }

    #[test]
    fn the_variant_comes_out_of_arch() {
        assert_eq!(split_arch("arm64/v8"), ("arm64".into(), Some("v8".into())));
        assert_eq!(split_arch("amd64"), ("amd64".into(), None));
    }

    #[test]
    fn offset_cursors_follow_the_total() {
        assert_eq!(cursors(0, 2, Some(5), 2), (Some("2".into()), None));
        assert_eq!(cursors(4, 2, Some(5), 1), (None, Some("2".into())));
        assert_eq!(cursors(0, 2, None, 2), (Some("2".into()), None));
    }
}
