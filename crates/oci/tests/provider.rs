//! The OCI provider against a mock registry (wiremock), never a real one.

#![allow(clippy::unwrap_used, reason = "tests may unwrap")]

use std::sync::Arc;

use oci::{Flavor, OciClient, REGISTRY_ID};
use registry::{Page, RegistryError, RegistryProvider};
use serde_json::json;
use wiremock::matchers::{body_string_contains, header, method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

const INDEX: &str = "application/vnd.oci.image.index.v1+json";
const IMAGE: &str = "application/vnd.oci.image.manifest.v1+json";
const CONFIG: &str = "application/vnd.oci.image.config.v1+json";
const D_INDEX: &str = "sha256:1111111111111111111111111111111111111111111111111111111111111111";
const D_AMD: &str = "sha256:2222222222222222222222222222222222222222222222222222222222222222";
const D_ARM: &str = "sha256:3333333333333333333333333333333333333333333333333333333333333333";
const D_CFG: &str = "sha256:4444444444444444444444444444444444444444444444444444444444444444";

fn client(server: &MockServer, user: Option<&str>, flavor: Flavor) -> OciClient {
    OciClient::new(
        reqwest::Client::new(),
        &server.uri(),
        user,
        user.map(|_| "s3cret".to_owned()),
        flavor,
        Arc::default(),
    )
    .unwrap()
}

/// `Authorization: Basic base64(u:s3cret)`.
const BASIC: &str = "Basic dTpzM2NyZXQ=";

#[tokio::test]
async fn basic_auth_is_sent_after_the_challenge_and_pages_follow_link() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v2/_catalog"))
        .and(header("authorization", BASIC))
        .and(query_param("n", "2"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("link", "</v2/_catalog?last=b&n=2>; rel=\"next\"")
                .set_body_json(json!({"repositories": ["a", "b"]})),
        )
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v2/_catalog"))
        .respond_with(
            ResponseTemplate::new(401).insert_header("www-authenticate", "Basic realm=\"reg\""),
        )
        .mount(&server)
        .await;

    let c = client(&server, Some("u"), Flavor::Generic);
    let page = Page {
        per_page: Some(2),
        cursor: None,
    };
    let repos = c.list_repositories(REGISTRY_ID, &page).await.unwrap();
    let names: Vec<_> = repos.items.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(names, ["a", "b"]);
    assert_eq!(repos.next_cursor.as_deref(), Some("b"));
    assert_eq!(repos.items[0].pull_count, None, "the spec counts no pulls");
}

#[tokio::test]
async fn bearer_tokens_come_from_the_realm_and_are_reused() {
    let server = MockServer::start().await;
    let realm = format!("{}/token", server.uri());
    Mock::given(method("GET"))
        .and(path("/token"))
        .and(query_param("service", "reg"))
        .and(query_param("scope", "registry:catalog:*"))
        .and(header("authorization", BASIC))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(json!({"token": "t-1", "expires_in": 300})),
        )
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v2/_catalog"))
        .and(header("authorization", "Bearer t-1"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(json!({"repositories": ["team/app"]})),
        )
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v2/_catalog"))
        .respond_with(ResponseTemplate::new(401).insert_header(
            "www-authenticate",
            format!("Bearer realm=\"{realm}\",service=\"reg\",scope=\"registry:catalog:*\""),
        ))
        .mount(&server)
        .await;

    let c = client(&server, Some("u"), Flavor::Generic);
    for _ in 0..2 {
        let repos = c
            .list_repositories(REGISTRY_ID, &Page::default())
            .await
            .unwrap();
        assert_eq!(repos.items[0].name, "team/app");
    }
}

#[tokio::test]
async fn a_wrong_password_fails_even_where_anonymous_reads_are_allowed() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v2/"))
        .and(header("authorization", BASIC))
        .respond_with(
            ResponseTemplate::new(401).insert_header("www-authenticate", "Basic realm=\"reg\""),
        )
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v2/"))
        .respond_with(ResponseTemplate::new(200))
        .mount(&server)
        .await;
    let err = client(&server, Some("u"), Flavor::Zot)
        .verify()
        .await
        .unwrap_err();
    assert!(matches!(err, RegistryError::Unauthorized(_)), "{err:?}");
    assert!(client(&server, None, Flavor::Zot).verify().await.is_ok());
}

#[tokio::test]
async fn a_rejected_login_is_unauthorized() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v2/"))
        .respond_with(
            ResponseTemplate::new(401).insert_header("www-authenticate", "Basic realm=\"reg\""),
        )
        .mount(&server)
        .await;
    let err = client(&server, Some("u"), Flavor::Generic)
        .verify()
        .await
        .unwrap_err();
    assert!(matches!(err, RegistryError::Unauthorized(_)), "{err:?}");
}

async fn mount_multi_arch(server: &MockServer) {
    Mock::given(method("GET"))
        .and(path("/v2/team/app/tags/list"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(json!({"name": "team/app", "tags": ["latest", "v1"]})),
        )
        .mount(server)
        .await;
    let index = json!({
        "schemaVersion": 2, "mediaType": INDEX,
        "manifests": [
            {"mediaType": IMAGE, "digest": D_AMD, "size": 500, "platform": {"os": "linux", "architecture": "amd64"}},
            {"mediaType": IMAGE, "digest": D_ARM, "size": 500, "platform": {"os": "linux", "architecture": "arm64", "variant": "v8"}},
            {"mediaType": IMAGE, "digest": D_CFG, "size": 500, "platform": {"os": "unknown", "architecture": "unknown"},
             "annotations": {"vnd.docker.reference.type": "attestation-manifest"}}
        ]
    });
    for tag in ["latest", "v1"] {
        Mock::given(method("GET"))
            .and(path(format!("/v2/team/app/manifests/{tag}")))
            .respond_with(
                ResponseTemplate::new(200)
                    .insert_header("docker-content-digest", D_INDEX)
                    .insert_header("content-type", INDEX)
                    .set_body_json(index.clone()),
            )
            .mount(server)
            .await;
    }
    for (digest, layer) in [(D_AMD, 1000), (D_ARM, 900)] {
        Mock::given(method("GET"))
            .and(path(format!("/v2/team/app/manifests/{digest}")))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "schemaVersion": 2, "mediaType": IMAGE,
                "config": {"mediaType": CONFIG, "digest": D_CFG, "size": 10},
                "layers": [{"digest": D_CFG, "size": layer}]
            })))
            .mount(server)
            .await;
    }
    Mock::given(method("GET"))
        .and(path(format!("/v2/team/app/blobs/{D_CFG}")))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "created": "2026-11-30T08:00:00Z", "os": "linux", "architecture": "amd64"
        })))
        .mount(server)
        .await;
}

#[tokio::test]
async fn tags_on_one_index_become_one_artifact_with_its_platforms() {
    let server = MockServer::start().await;
    mount_multi_arch(&server).await;
    let c = client(&server, None, Flavor::Generic);
    let arts = c
        .list_artifacts(REGISTRY_ID, "team/app", &Page::default())
        .await
        .unwrap();
    assert_eq!(arts.items.len(), 1);
    let a = &arts.items[0];
    assert_eq!(a.digest, D_INDEX);
    let tags: Vec<_> = a.tags.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(tags, ["latest", "v1"]);
    assert_eq!(
        a.size_bytes,
        1010 + 910,
        "both images, attestation left out"
    );
    assert_eq!(a.pushed_at.as_deref(), Some("2026-11-30T08:00:00Z"));
    let p = a.platforms.as_ref().unwrap();
    assert_eq!(p.len(), 2);
    assert_eq!(
        (p[1].architecture.as_str(), p[1].variant.as_deref()),
        ("arm64", Some("v8"))
    );
    assert_eq!(p[0].size_bytes, Some(1010));

    // A second listing reads only the tags' digests: details are cached.
    let before = server.received_requests().await.unwrap().len();
    c.list_artifacts(REGISTRY_ID, "team/app", &Page::default())
        .await
        .unwrap();
    let after = server.received_requests().await.unwrap().len();
    assert_eq!(
        after - before,
        1,
        "only tags/list; tag digests are fresh for a minute"
    );
}

#[tokio::test]
async fn a_registry_with_deletes_off_says_so() {
    let server = MockServer::start().await;
    Mock::given(method("DELETE"))
        .and(path(format!("/v2/team/app/manifests/{D_INDEX}")))
        .respond_with(ResponseTemplate::new(405).set_body_json(json!({
            "errors": [{"code": "UNSUPPORTED", "message": "The operation is unsupported."}]
        })))
        .mount(&server)
        .await;
    let c = client(&server, None, Flavor::Generic);
    let err = c
        .delete_artifact(REGISTRY_ID, "team/app", D_INDEX)
        .await
        .unwrap_err();
    assert!(
        matches!(err, RegistryError::Unsupported(m) if m.contains("REGISTRY_STORAGE_DELETE_ENABLED")),
        "{err:?}"
    );
    let err = c
        .delete_repository(REGISTRY_ID, "team/app")
        .await
        .unwrap_err();
    assert!(matches!(err, RegistryError::Unsupported(_)));
    let err = c
        .delete_artifact(REGISTRY_ID, "team/app", "latest")
        .await
        .unwrap_err();
    assert!(
        matches!(err, RegistryError::BadRequest(_)),
        "by digest only"
    );
}

#[tokio::test]
async fn zot_lists_images_through_search() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v2/_zot/ext/search"))
        .and(body_string_contains("ImageList(repo: \\\"team/app\\\""))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"data": {"ImageList": {
            "Page": {"TotalCount": 3, "ItemCount": 3},
            "Results": [
                {"Tag": "latest", "Digest": D_INDEX, "MediaType": INDEX, "Size": "1920",
                 "PushTimestamp": "2026-11-30T09:00:00Z", "LastPullTimestamp": "1970-01-01T00:00:00Z",
                 "Manifests": [
                    {"Size": "1010", "Platform": {"Os": "linux", "Arch": "amd64"}},
                    {"Size": "910", "Platform": {"Os": "linux", "Arch": "arm64/v8"}}
                 ]},
                {"Tag": "v1", "Digest": D_INDEX, "MediaType": INDEX, "Size": "1920",
                 "PushTimestamp": "2026-11-30T09:00:00Z", "Manifests": []},
                {"Tag": "old", "Digest": D_AMD, "MediaType": IMAGE, "Size": "1010",
                 "PushTimestamp": "2026-10-01T09:00:00Z", "LastPullTimestamp": "2026-11-01T00:00:00Z",
                 "Manifests": [{"Size": "1010", "Platform": {"Os": "linux", "Arch": "amd64"}}]}
            ]
        }}})))
        .mount(&server)
        .await;

    let c = client(&server, None, Flavor::Zot);
    let arts = c
        .list_artifacts(REGISTRY_ID, "team/app", &Page::default())
        .await
        .unwrap();
    assert_eq!(arts.items.len(), 2);
    assert_eq!(arts.items[0].tags.len(), 2);
    assert_eq!(arts.items[0].size_bytes, 1920);
    assert_eq!(
        arts.items[0].pushed_at.as_deref(),
        Some("2026-11-30T09:00:00Z")
    );
    assert_eq!(arts.items[0].pulled_at, None, "zero time is never");
    assert_eq!(arts.items[0].platforms.as_ref().unwrap().len(), 2);
    assert_eq!(
        arts.items[1].pulled_at.as_deref(),
        Some("2026-11-01T00:00:00Z")
    );
}

#[tokio::test]
async fn zot_without_search_falls_back_to_the_distribution_api() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v2/_zot/ext/search"))
        .respond_with(ResponseTemplate::new(404))
        .mount(&server)
        .await;
    mount_multi_arch(&server).await;
    let c = client(&server, None, Flavor::Zot);
    let arts = c
        .list_artifacts(REGISTRY_ID, "team/app", &Page::default())
        .await
        .unwrap();
    assert_eq!(arts.items[0].digest, D_INDEX);
}

#[tokio::test]
async fn bad_names_and_other_registries_never_reach_the_server() {
    let server = MockServer::start().await;
    let c = client(&server, None, Flavor::Zot);
    assert!(c
        .list_artifacts(REGISTRY_ID, "x\") { evil }", &Page::default())
        .await
        .is_err());
    assert!(matches!(
        c.list_repositories("other", &Page::default()).await,
        Err(RegistryError::NotFound(_))
    ));
    assert!(server.received_requests().await.unwrap().is_empty());
}
