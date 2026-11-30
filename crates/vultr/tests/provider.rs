//! The Vultr provider against a mock API.

#![allow(clippy::unwrap_used, reason = "tests may unwrap")]

use std::sync::Arc;
use std::time::Duration;

use registry::{DockerCredentialsRequest, Page, RegistryError, RegistryProvider};
use serde_json::json;
use vultr::oauth::{self, OAuthClient};
use vultr::{RateLimiter, VultrClient};
use wiremock::matchers::{body_string_contains, header, method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

async fn setup() -> (MockServer, VultrClient) {
    let server = MockServer::start().await;
    let client = VultrClient::new(
        reqwest::Client::new(),
        &server.uri(),
        "test-key",
        Arc::new(RateLimiter::new(Duration::from_millis(1))),
    )
    .unwrap();
    (server, client)
}

#[tokio::test]
async fn list_registries_sends_the_bearer_and_maps_cursors() {
    let (server, client) = setup().await;
    Mock::given(method("GET"))
        .and(path("/v2/registries"))
        .and(header("authorization", "Bearer test-key"))
        .and(query_param("cursor", "c1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "registries": [{
                "id": "r1",
                "name": "prod",
                "urn": "sjc.vultrcr.com/prod",
                "public": false,
                "date_created": "2026-01-01 00:00:00",
                "storage": {"used": {"bytes": 1024.0}, "allowed": {"bytes": 2048.0}},
                "root_user": {"username": "root-user", "password": "must-not-leak"},
                "metadata": {
                    "region": {"name": "sjc"},
                    "subscription": {"billing": {"monthly_price": 5.0}}
                }
            }],
            "meta": {"total": 3, "links": {"next": "c2", "prev": ""}}
        })))
        .expect(1)
        .mount(&server)
        .await;

    let page = Page {
        per_page: None,
        cursor: Some("c1".into()),
    };
    let result = client.list_registries(&page).await.unwrap();

    assert_eq!(result.items.len(), 1);
    let r = &result.items[0];
    assert_eq!(r.region.as_deref(), Some("sjc"));
    assert_eq!(r.storage_used_bytes, Some(1024.0));
    assert_eq!(r.root_username.as_deref(), Some("root-user"));
    assert_eq!(result.next_cursor.as_deref(), Some("c2"));
    assert_eq!(result.prev_cursor, None);
    assert!(!serde_json::to_string(r).unwrap().contains("must-not-leak"));
}

#[tokio::test]
async fn repositories_are_addressed_by_their_image_id() {
    // Shape seen on a live account: `image` is base64url of the name without
    // the registry prefix, and the API rejects the name in its place.
    let (server, client) = setup().await;
    Mock::given(method("GET"))
        .and(path("/v2/registry/r1/repositories"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "repositories": [{
                "name": "ngsid/simjos/backend",
                "image": "c2ltam9zL2JhY2tlbmQ",
                "description": "",
                "added_at": "2026-11-29T14:23:51.435Z",
                "updated_at": "2026-11-29T14:59:06.894Z",
                "pull_count": 14,
                "artifact_count": 3
            }],
            "meta": {"total": 1, "links": {"next": "", "prev": ""}}
        })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v2/registry/r1/repository/c2ltam9zL2JhY2tlbmQ/artifacts"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "artifacts": [{
                "digest": "sha256:abc",
                "type": "IMAGE",
                "manifest_media_type": "application/vnd.oci.image.manifest.v1+json",
                "size": 4096,
                "push_time": "2026-02-01T00:00:00Z",
                "pull_time": "0001-01-01T00:00:00Z",
                "tags": [{"name": "v1", "immutable": false, "push_time": "2026-02-01T00:00:00Z", "pull_time": ""}]
            }],
            "meta": {"total": 1, "links": {"next": "", "prev": ""}}
        })))
        .mount(&server)
        .await;

    let repos = client
        .list_repositories("r1", &Page::default())
        .await
        .unwrap();
    let repo = &repos.items[0];
    assert_eq!(repo.name, "ngsid/simjos/backend");
    assert_eq!(repo.id, "c2ltam9zL2JhY2tlbmQ");

    let result = client
        .list_artifacts("r1", &repo.id, &Page::default())
        .await
        .unwrap();

    let a = &result.items[0];
    assert_eq!(a.kind.as_deref(), Some("IMAGE"));
    assert_eq!(a.tags[0].name, "v1");
    assert_eq!(a.pulled_at, None, "zero time means never pulled");
    assert_eq!(result.next_cursor, None);
}

#[tokio::test]
async fn delete_artifact_requires_a_digest() {
    let (server, client) = setup().await;
    Mock::given(method("DELETE"))
        .and(path("/v2/registry/r1/repository/app/artifact/sha256:abc"))
        .respond_with(ResponseTemplate::new(204))
        .expect(1)
        .mount(&server)
        .await;

    client
        .delete_artifact("r1", "app", "sha256:abc")
        .await
        .unwrap();
    let err = client
        .delete_artifact("r1", "app", "latest")
        .await
        .unwrap_err();
    assert!(matches!(err, RegistryError::BadRequest(_)));
}

#[tokio::test]
async fn retries_after_429_then_succeeds() {
    let (server, client) = setup().await;
    Mock::given(method("GET"))
        .and(path("/v2/registries"))
        .respond_with(ResponseTemplate::new(429).insert_header("retry-after", "0"))
        .up_to_n_times(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v2/registries"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"registries": []})))
        .mount(&server)
        .await;

    let result = client.list_registries(&Page::default()).await.unwrap();
    assert!(result.items.is_empty());
}

#[tokio::test]
async fn rejected_key_maps_to_unauthorized_with_the_vultr_message() {
    let (server, client) = setup().await;
    Mock::given(method("GET"))
        .and(path("/v2/registries"))
        .respond_with(
            ResponseTemplate::new(401)
                .set_body_json(json!({"error": "Invalid API token.", "status": 401})),
        )
        .mount(&server)
        .await;

    let err = client.verify().await.unwrap_err();
    assert!(matches!(err, RegistryError::Unauthorized(m) if m == "Invalid API token."));
}

#[tokio::test]
async fn docker_credentials_use_options_with_query_parameters() {
    let (server, client) = setup().await;
    Mock::given(method("OPTIONS"))
        .and(path("/v2/registry/r1/docker-credentials"))
        .and(query_param("expiry_seconds", "3600"))
        .and(query_param("read_write", "true"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "auths": {"sjc.vultrcr.com": {"auth": "dXNlcjpwYXNz"}}
        })))
        .mount(&server)
        .await;

    let creds = client
        .docker_credentials(
            "r1",
            DockerCredentialsRequest {
                expiry_seconds: Some(3600),
                read_write: true,
            },
        )
        .await
        .unwrap();
    assert!(creds["auths"]["sjc.vultrcr.com"]["auth"].is_string());
}

#[tokio::test]
async fn plans_come_back_cheapest_first() {
    let (server, client) = setup().await;
    Mock::given(method("GET"))
        .and(path("/v2/registry/plan/list"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "plans": {
                "business": {"vanity_name": "Business", "max_storage_mb": 50000, "monthly_price": 20},
                "start_up": {"vanity_name": "Start Up", "max_storage_mb": 10000, "monthly_price": 5}
            }
        })))
        .mount(&server)
        .await;

    let plans = client.list_plans().await.unwrap();
    assert_eq!(plans[0].id, "start_up");
    assert_eq!(plans[1].name, "Business");
}

#[tokio::test]
async fn retention_rule_reads_its_parameter_and_selectors() {
    let (server, client) = setup().await;
    Mock::given(method("GET"))
        .and(path("/v2/registry/r1/retention/rules"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "retention_rules": [{
                "id": 7,
                "disabled": false,
                "action": "retain",
                "template": "latestPushedK",
                "params": {"latestPushedK": 10},
                "scope_selector": {"repository": [{"decoration": "repoMatches", "kind": "doublestar", "pattern": "**"}]},
                "tag_selectors": [{"decoration": "matches", "kind": "doublestar", "pattern": "v*"}]
            }]
        })))
        .mount(&server)
        .await;

    let rules = client
        .list_retention_rules("r1", &Page::default())
        .await
        .unwrap();
    let rule = &rules.items[0];
    assert_eq!(rule.param, Some(10));
    assert_eq!(rule.repositories[0].pattern, "**");
    assert_eq!(rule.tags[0].pattern, "v*");
}

#[tokio::test]
async fn oauth_exchange_posts_the_pkce_verifier() {
    // Shape from Vultr's "How to Use PKCE with Vultr OAuth": HTTP Basic client
    // auth and a `redirect_url` field.
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v2/oidc/provider/p1/token"))
        .and(header("authorization", "Basic Y2lkOmNz"))
        .and(body_string_contains("grant_type=authorization_code"))
        .and(body_string_contains("code_verifier=ver"))
        .and(body_string_contains(
            "redirect_url=http%3A%2F%2Flocalhost%2Fcb",
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "access_token": "at", "refresh_token": "rt", "expires_in": 3600, "token_type": "Bearer"
        })))
        .mount(&server)
        .await;

    let tokens = oauth::exchange_code(
        &reqwest::Client::new(),
        &format!("{}/v2/oidc/provider/p1/token", server.uri()),
        OAuthClient {
            id: "cid",
            secret: "cs",
        },
        "code",
        "ver",
        "http://localhost/cb",
    )
    .await
    .unwrap();
    assert_eq!(tokens.access_token, "at");
    assert_eq!(tokens.refresh_token.as_deref(), Some("rt"));
    assert!(!format!("{tokens:?}").contains("\"at\""));
}

#[tokio::test]
async fn oauth_client_secret_never_goes_in_the_body() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(body_string_contains("cs"))
        .respond_with(ResponseTemplate::new(500))
        .with_priority(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(json!({"access_token": "at2", "refresh_token": "rt2"})),
        )
        .mount(&server)
        .await;

    let tokens = oauth::refresh(
        &reqwest::Client::new(),
        &server.uri(),
        OAuthClient {
            id: "cid",
            secret: "cs",
        },
        "rt1",
    )
    .await
    .unwrap();
    assert_eq!(
        tokens.refresh_token.as_deref(),
        Some("rt2"),
        "rotated token returned"
    );
}

#[tokio::test]
async fn oauth_discovery_names_the_consent_and_token_endpoints() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(
            "/v2/oidc/provider/p1/.well-known/openid-configuration",
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "issuer": "https://api.vultr.com/v2/oidc/provider/p1",
            "authorization_endpoint": "https://console.vultr.com/oauth/authorize",
            "token_endpoint": "https://api.vultr.com/v2/oidc/provider/p1/token"
        })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .respond_with(
            ResponseTemplate::new(404)
                .set_body_json(json!({"error": "Provider Not Found", "status": 404})),
        )
        .mount(&server)
        .await;

    let d = oauth::discover(&reqwest::Client::new(), &server.uri(), "p1")
        .await
        .unwrap();
    assert_eq!(
        d.authorization_endpoint,
        "https://console.vultr.com/oauth/authorize"
    );
    assert!(d.token_endpoint.ends_with("/p1/token"));

    let err = oauth::discover(&reqwest::Client::new(), &server.uri(), "nope")
        .await
        .unwrap_err();
    assert!(matches!(err, RegistryError::NotFound(_)));
}

#[tokio::test]
async fn oauth_invalid_grant_is_unauthorized() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(400).set_body_json(json!({
            "error": "invalid_grant", "error_description": "refresh token revoked"
        })))
        .mount(&server)
        .await;

    let err = oauth::refresh(
        &reqwest::Client::new(),
        &server.uri(),
        OAuthClient {
            id: "cid",
            secret: "cs",
        },
        "old",
    )
    .await
    .unwrap_err();
    assert!(matches!(err, RegistryError::Unauthorized(m) if m.contains("invalid_grant")));
}

#[tokio::test]
async fn retention_rules_without_a_policy_are_an_empty_list() {
    // Live shape: a registry that never had a rule answers 404, not [].
    let (server, client) = setup().await;
    Mock::given(method("GET"))
        .and(path("/v2/registry/r1/retention/rules"))
        .respond_with(ResponseTemplate::new(404).set_body_json(json!({
            "error": "Registry does not have a Retention Policy", "status": 404
        })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v2/registry/gone/retention/rules"))
        .respond_with(
            ResponseTemplate::new(404).set_body_json(json!({"error": "Not found.", "status": 404})),
        )
        .mount(&server)
        .await;

    let rules = client
        .list_retention_rules("r1", &Page::default())
        .await
        .unwrap();
    assert!(rules.items.is_empty());

    let err = client
        .list_retention_rules("gone", &Page::default())
        .await
        .unwrap_err();
    assert!(
        matches!(err, RegistryError::NotFound(_)),
        "other 404s stay errors"
    );
}
