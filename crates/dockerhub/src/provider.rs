//! [`RegistryProvider`] for Docker Hub: namespaces as registries.

use async_trait::async_trait;
use registry::{
    Artifact, Capabilities, Page, Paged, Registry, RegistryError, RegistryProvider, RegistryResult,
    Repository,
};

use crate::client::DockerHubClient;
use crate::wire::{group_tags, PageOf, WireRepository, WireTag};
use crate::CAPABILITIES;

/// Hub pages hold at most 100 results.
const MAX_PAGE_SIZE: u32 = 100;
const DEFAULT_PAGE_SIZE: u32 = 50;

const NO_DELETE: &str = "deleting images on Docker Hub (its API has no documented delete)";

/// Page number from the cursor; Hub pages start at 1.
fn page_number(page: &Page) -> u32 {
    page.cursor
        .as_deref()
        .and_then(|c| c.parse::<u32>().ok())
        .filter(|n| *n >= 1)
        .unwrap_or(1)
}

fn page_size(page: &Page) -> u32 {
    page.per_page
        .unwrap_or(DEFAULT_PAGE_SIZE)
        .clamp(1, MAX_PAGE_SIZE)
}

fn cursors<T>(number: u32, wire: &PageOf<T>) -> (Option<String>, Option<String>) {
    let next = wire.next.as_ref().map(|_| (number + 1).to_string());
    let prev = (number > 1).then(|| (number - 1).to_string());
    (next, prev)
}

impl DockerHubClient {
    fn namespace_registry(ns: &str) -> Registry {
        Registry {
            id: ns.to_owned(),
            name: ns.to_owned(),
            urn: format!("docker.io/{ns}"),
            public: None,
            region: None,
            created_at: None,
            storage_used_bytes: None,
            storage_allowed_bytes: None,
            monthly_price: None,
            root_username: None,
        }
    }

    /// Only configured namespaces are browsable, so an id in a URL cannot
    /// reach somebody else's public namespace through this provider.
    fn check_namespace(&self, ns: &str) -> RegistryResult<()> {
        if self.namespaces().iter().any(|n| n == ns) {
            Ok(())
        } else {
            Err(RegistryError::NotFound(format!(
                "namespace `{ns}` is not configured on this provider"
            )))
        }
    }

    fn repositories_url(&self, ns: &str) -> url::Url {
        self.url(&["v2", "namespaces", ns, "repositories"])
    }
}

#[async_trait]
impl RegistryProvider for DockerHubClient {
    fn capabilities(&self) -> Capabilities {
        CAPABILITIES
    }

    async fn verify(&self) -> RegistryResult<()> {
        let ns = self.namespaces().first().cloned().unwrap_or_default();
        let mut url = self.repositories_url(&ns);
        url.query_pairs_mut().append_pair("page_size", "1");
        let _: PageOf<WireRepository> = self.get(url).await?;
        Ok(())
    }

    async fn list_registries(&self, _page: &Page) -> RegistryResult<Paged<Registry>> {
        let items: Vec<Registry> = self
            .namespaces()
            .iter()
            .map(|ns| Self::namespace_registry(ns))
            .collect();
        Ok(Paged {
            total: Some(items.len() as u64),
            items,
            next_cursor: None,
            prev_cursor: None,
        })
    }

    async fn get_registry(&self, registry_id: &str) -> RegistryResult<Registry> {
        self.check_namespace(registry_id)?;
        Ok(Self::namespace_registry(registry_id))
    }

    async fn list_repositories(
        &self,
        registry_id: &str,
        page: &Page,
    ) -> RegistryResult<Paged<Repository>> {
        self.check_namespace(registry_id)?;
        let number = page_number(page);
        let mut url = self.repositories_url(registry_id);
        url.query_pairs_mut()
            .append_pair("page", &number.to_string())
            .append_pair("page_size", &page_size(page).to_string());
        let wire: PageOf<WireRepository> = self.get(url).await?;
        let (next_cursor, prev_cursor) = cursors(number, &wire);
        Ok(Paged {
            total: wire.count,
            items: wire
                .results
                .into_iter()
                .map(|r| r.into_repository(registry_id))
                .collect(),
            next_cursor,
            prev_cursor,
        })
    }

    async fn get_repository(&self, registry_id: &str, image: &str) -> RegistryResult<Repository> {
        self.check_namespace(registry_id)?;
        let url = self.url(&["v2", "namespaces", registry_id, "repositories", image]);
        let wire: WireRepository = self.get(url).await?;
        Ok(wire.into_repository(registry_id))
    }

    async fn delete_repository(&self, _registry_id: &str, _image: &str) -> RegistryResult<()> {
        Err(RegistryError::Unsupported(NO_DELETE))
    }

    async fn list_artifacts(
        &self,
        registry_id: &str,
        image: &str,
        page: &Page,
    ) -> RegistryResult<Paged<Artifact>> {
        self.check_namespace(registry_id)?;
        let number = page_number(page);
        let mut url = self.url(&[
            "v2",
            "namespaces",
            registry_id,
            "repositories",
            image,
            "tags",
        ]);
        url.query_pairs_mut()
            .append_pair("page", &number.to_string())
            .append_pair("page_size", &page_size(page).to_string());
        let wire: PageOf<WireTag> = self.get(url).await?;
        let (next_cursor, prev_cursor) = cursors(number, &wire);
        // `count` is tags, not artifacts, so no total is reported.
        Ok(Paged {
            total: None,
            items: group_tags(wire.results),
            next_cursor,
            prev_cursor,
        })
    }

    async fn delete_artifact(
        &self,
        _registry_id: &str,
        _image: &str,
        _digest: &str,
    ) -> RegistryResult<()> {
        Err(RegistryError::Unsupported(NO_DELETE))
    }
}
