//! Docker Hub client against a mock Hub API. Shapes follow
//! `docs.docker.com/reference/api/hub/latest.yaml`.
#![allow(clippy::unwrap_used, reason = "tests may unwrap")]

use std::sync::Arc;

use dockerhub::{DockerHubClient, TokenCache};
use registry::{Page, RegistryError, RegistryProvider};
use serde_json::json;
use wiremock::matchers::{body_json, header, method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

async fn setup(namespaces: &[&str]) -> (MockServer, DockerHubClient) {
    let server = MockServer::start().await;
    let ns: Vec<String> = namespaces.iter().map(|s| (*s).to_owned()).collect();
    let client = DockerHubClient::new(
        reqwest::Client::new(),
        &server.uri(),
        "me",
        "dckr_pat_secret",
        &ns,
        Arc::new(TokenCache::default()),
    )
    .unwrap();
    (server, client)
}

async fn mount_token(server: &MockServer, token: &str, times: u64) {
    Mock::given(method("POST"))
        .and(path("/v2/auth/token"))
        .and(body_json(
            json!({"identifier": "me", "secret": "dckr_pat_secret"}),
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"access_token": token})))
        .expect(times)
        .mount(server)
        .await;
}

#[tokio::test]
async fn namespaces_are_the_account_then_the_organizations() {
    let (_server, client) = setup(&["myorg", "me"]).await;
    let regs = client.list_registries(&Page::default()).await.unwrap();
    let names: Vec<&str> = regs.items.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(names, ["me", "myorg"]);
    assert_eq!(regs.items[1].urn, "docker.io/myorg");
    assert_eq!(regs.items[0].public, None);
}

#[tokio::test]
async fn one_token_serves_several_calls() {
    let (server, client) = setup(&[]).await;
    mount_token(&server, "jwt-1", 1).await;
    Mock::given(method("GET"))
        .and(path("/v2/namespaces/me/repositories"))
        .and(header("authorization", "Bearer jwt-1"))
        .and(query_param("page", "2"))
        .and(query_param("page_size", "10"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "count": 25, "next": "https://hub.docker.com/v2/namespaces/me/repositories?page=3",
            "previous": "x",
            "results": [{
                "name": "app", "namespace": "me", "description": "web", "is_private": true,
                "pull_count": 7, "last_updated": "2026-11-01T00:00:00Z", "date_registered": "2026-01-01T00:00:00Z",
                "status": 1, "status_description": "active"
            }, {
                "name": "old", "namespace": "me", "status": 6, "status_description": "archived"
            }]
        })))
        .expect(2)
        .mount(&server)
        .await;

    let page = Page {
        per_page: Some(10),
        cursor: Some("2".into()),
    };
    let repos = client.list_repositories("me", &page).await.unwrap();
    client.list_repositories("me", &page).await.unwrap();

    let r = &repos.items[0];
    assert_eq!((r.id.as_str(), r.name.as_str()), ("app", "me/app"));
    assert_eq!(r.artifact_count, None);
    assert!(!r.archived);
    assert!(repos.items[1].archived, "status 6 is archived");
    assert_eq!(repos.total, Some(25));
    assert_eq!(repos.next_cursor.as_deref(), Some("3"));
    assert_eq!(repos.prev_cursor.as_deref(), Some("1"));
}

#[tokio::test]
async fn an_expired_session_gets_one_new_token() {
    let (server, client) = setup(&[]).await;
    mount_token(&server, "jwt", 2).await;
    Mock::given(method("GET"))
        .and(path("/v2/namespaces/me/repositories/app"))
        .respond_with(ResponseTemplate::new(401).set_body_json(json!({"message": "expired"})))
        .up_to_n_times(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v2/namespaces/me/repositories/app"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(json!({"name": "app", "namespace": "me"})),
        )
        .mount(&server)
        .await;

    let repo = client.get_repository("me", "app").await.unwrap();
    assert_eq!(repo.name, "me/app");
}

#[tokio::test]
async fn tags_group_into_artifacts_by_digest() {
    let (server, client) = setup(&[]).await;
    mount_token(&server, "jwt", 1).await;
    Mock::given(method("GET"))
        .and(path("/v2/namespaces/me/repositories/app/tags"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "count": 3, "next": null, "previous": null,
            "results": [
                {"name": "latest", "digest": "sha256:aaa", "full_size": 100, "tag_last_pushed": "2026-11-02T00:00:00Z", "tag_last_pulled": null,
                 "media_type": "application/vnd.oci.image.index.v1+json",
                 "images": [
                    {"architecture": "amd64", "os": "linux", "variant": null, "digest": "sha256:img1", "size": 100},
                    {"architecture": "arm64", "os": "linux", "variant": "v8", "digest": "sha256:img2", "size": 95},
                    {"architecture": "unknown", "os": "unknown", "variant": null, "digest": "sha256:att1", "size": 1218}
                 ]},
                {"name": "v2", "digest": "sha256:aaa", "full_size": 100, "tag_last_pushed": "2026-11-01T00:00:00Z", "tag_last_pulled": "2026-11-03T00:00:00Z"},
                {"name": "v1", "full_size": 90, "tag_last_pushed": "2026-10-01T00:00:00Z",
                 "images": [{"architecture": "amd64", "digest": "sha256:bbb", "size": 90}]}
            ]
        })))
        .mount(&server)
        .await;

    let arts = client
        .list_artifacts("me", "app", &Page::default())
        .await
        .unwrap();
    assert_eq!(arts.items.len(), 2);
    assert_eq!(arts.items[0].digest, "sha256:aaa");
    assert_eq!(arts.items[0].tags.len(), 2);
    assert_eq!(
        arts.items[0].pulled_at.as_deref(),
        Some("2026-11-03T00:00:00Z")
    );
    assert_eq!(
        arts.items[1].digest, "sha256:bbb",
        "falls back to the image digest"
    );
    let platforms: Vec<_> = arts.items[0]
        .platforms
        .as_ref()
        .unwrap()
        .iter()
        .map(|p| (p.os.as_str(), p.architecture.as_str(), p.variant.as_deref()))
        .collect();
    assert_eq!(
        platforms,
        [("linux", "amd64", None), ("linux", "arm64", Some("v8"))],
        "the buildx attestation is not a platform"
    );
    assert_eq!(arts.next_cursor, None);
}

#[tokio::test]
async fn unconfigured_namespaces_are_not_reachable() {
    let (server, client) = setup(&["myorg"]).await;
    let err = client
        .list_repositories("someone-else", &Page::default())
        .await
        .unwrap_err();
    assert!(matches!(err, RegistryError::NotFound(_)));
    assert!(
        server.received_requests().await.unwrap().is_empty(),
        "no request leaves"
    );
}

#[tokio::test]
async fn a_rejected_token_is_unauthorized_and_deletes_are_unsupported() {
    let (server, client) = setup(&[]).await;
    Mock::given(method("POST"))
        .and(path("/v2/auth/token"))
        .respond_with(
            ResponseTemplate::new(401)
                .set_body_json(json!({"detail": "Incorrect authentication credentials"})),
        )
        .mount(&server)
        .await;

    assert!(matches!(
        client.verify().await.unwrap_err(),
        RegistryError::Unauthorized(_)
    ));
    assert!(!format!("{client:?}").contains("dckr_pat_secret"));
    assert!(matches!(
        client
            .delete_artifact("me", "app", "sha256:aaa")
            .await
            .unwrap_err(),
        RegistryError::Unsupported(_)
    ));
    assert!(matches!(
        client.delete_repository("me", "app").await.unwrap_err(),
        RegistryError::Unsupported(_)
    ));
}
