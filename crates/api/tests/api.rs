//! Router + PostgreSQL + mock Vultr. Skipped unless `TEST_DATABASE_URL` is set.

#![allow(clippy::unwrap_used, reason = "tests may unwrap")]

use api::AppState;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use axum::Router;
use domain::{UserRole, VultrConfig};
use serde_json::{json, Value};
use storage::{SecretBox, Store};
use tower::ServiceExt;
use wiremock::matchers::{body_string_contains, header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const KEY: &str = "MDEyMzQ1Njc4OWFiY2RlZjAxMjM0NTY3ODlhYmNkZWY=";

struct Ctx {
    app: Router,
    vultr: MockServer,
    admin: String,
    viewer: String,
    viewer_id: String,
}

/// Replace the viewer's grants (as admin).
async fn grant(ctx: &Ctx, grants: Value) {
    let (status, body) = send(
        &ctx.app,
        "PUT",
        &format!("/api/users/{}/grants", ctx.viewer_id),
        Some(&ctx.admin),
        Some(grants),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

async fn setup() -> Option<Ctx> {
    setup_with_oauth_client(true).await
}

async fn setup_with_oauth_client(configured: bool) -> Option<Ctx> {
    setup_with(configured, "http://localhost:8080/oauth/callback").await
}

async fn setup_with(configured: bool, redirect_uris: &str) -> Option<Ctx> {
    let url = std::env::var("TEST_DATABASE_URL").ok()?;
    let store = Store::connect(&url, 4, SecretBox::from_base64(KEY).unwrap())
        .await
        .unwrap();
    let viewer_name = format!("viewer-{}", uuid::Uuid::new_v4());
    let viewer_id = store
        .create_user(&viewer_name, "viewer-pass", UserRole::User)
        .await
        .unwrap()
        .id;
    let vultr = MockServer::start().await;
    let config = VultrConfig {
        api_base: vultr.uri(),
        oauth_client_id: if configured {
            "cid".into()
        } else {
            String::new()
        },
        oauth_client_secret: if configured {
            "cs".into()
        } else {
            String::new()
        },
        oauth_provider_id: if configured {
            "oidc-1".into()
        } else {
            String::new()
        },
        oauth_redirect_uri: redirect_uris.into(),
        oauth_scope: String::new(),
    };
    let state = AppState::new(store, "jwt-secret", 3600, config, None)
        .unwrap()
        .with_dockerhub_base(&vultr.uri());
    let app = api::router(state);
    let admin = login(&app, "admin", "admin").await;
    let viewer = login(&app, &viewer_name, "viewer-pass").await;
    Some(Ctx {
        app,
        vultr,
        admin,
        viewer,
        viewer_id,
    })
}

async fn send(
    app: &Router,
    method: &str,
    uri: &str,
    token: Option<&str>,
    body: Option<Value>,
) -> (StatusCode, Value) {
    send_from(app, None, method, uri, token, body).await
}

/// [`send`] from a browser on `origin`, which it puts in the `Origin` header.
async fn send_from(
    app: &Router,
    origin: Option<&str>,
    method: &str,
    uri: &str,
    token: Option<&str>,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let mut req = Request::builder().method(method).uri(uri);
    if let Some(o) = origin {
        req = req.header("origin", o);
    }
    if let Some(t) = token {
        req = req.header("authorization", format!("Bearer {t}"));
    }
    let req = match body {
        Some(b) => req
            .header("content-type", "application/json")
            .body(Body::from(b.to_string())),
        None => req.body(Body::empty()),
    }
    .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    let status = resp.status();
    let bytes = axum::body::to_bytes(resp.into_body(), 1 << 20)
        .await
        .unwrap();
    let value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    (status, value)
}

async fn login(app: &Router, username: &str, password: &str) -> String {
    let (status, body) = send(
        app,
        "POST",
        "/auth/login",
        None,
        Some(json!({ "username": username, "password": password })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "login {username}: {body}");
    body["token"].as_str().unwrap().to_owned()
}

#[tokio::test]
async fn api_key_provider_flow_and_role_checks() {
    let Some(ctx) = setup().await else {
        eprintln!("TEST_DATABASE_URL not set; skipping");
        return;
    };
    Mock::given(method("GET"))
        .and(path("/v2/registries"))
        .and(header("authorization", "Bearer good-key-1234"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"registries": []})))
        .mount(&ctx.vultr)
        .await;
    Mock::given(method("GET"))
        .and(path("/v2/registries"))
        .and(header("authorization", "Bearer bad-key"))
        .respond_with(
            ResponseTemplate::new(401).set_body_json(json!({"error": "Invalid API token."})),
        )
        .mount(&ctx.vultr)
        .await;
    Mock::given(method("GET"))
        .and(path("/v2/registry/r1/repository/team%2Fapp/artifacts"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "artifacts": [{"digest": "sha256:abc", "size": 1, "tags": [{"name": "v1"}]}]
        })))
        .mount(&ctx.vultr)
        .await;
    Mock::given(method("DELETE"))
        .and(path(
            "/v2/registry/r1/repository/team%2Fapp/artifact/sha256:abc",
        ))
        .respond_with(ResponseTemplate::new(204))
        .expect(1)
        .mount(&ctx.vultr)
        .await;

    let (status, _) = send(&ctx.app, "GET", "/api/providers", None, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    let new =
        json!({"name": "vultr", "kind": "vultr", "auth_method": "api_key", "api_key": "bad-key"});
    let (status, body) = send(
        &ctx.app,
        "POST",
        "/api/providers",
        Some(&ctx.admin),
        Some(new),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");

    let new = json!({"name": "vultr", "kind": "vultr", "auth_method": "api_key", "api_key": "good-key-1234"});
    let (status, _) = send(
        &ctx.app,
        "POST",
        "/api/providers",
        Some(&ctx.viewer),
        Some(new.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, provider) = send(
        &ctx.app,
        "POST",
        "/api/providers",
        Some(&ctx.admin),
        Some(new),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    assert!(
        !provider.to_string().contains("good-key-1234"),
        "key leaked: {provider}"
    );
    assert_eq!(provider["secret_hint"], "1234");
    assert_eq!(provider["capabilities"]["retention"], true);
    let pid = provider["id"].as_str().unwrap();

    let artifacts = format!("/api/providers/{pid}/registries/r1/repositories/team%2Fapp/artifacts");
    let (status, _) = send(&ctx.app, "GET", &artifacts, Some(&ctx.viewer), None).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "no grant, no access");
    let (_, providers) = send(&ctx.app, "GET", "/api/providers", Some(&ctx.viewer), None).await;
    assert_eq!(providers, json!([]), "ungranted providers are hidden");

    grant(
        &ctx,
        json!([{"provider_id": pid, "registry_id": "r1", "read": true}]),
    )
    .await;
    let (status, body) = send(&ctx.app, "GET", &artifacts, Some(&ctx.viewer), None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["items"][0]["tags"][0]["name"], "v1");
    let other = format!("/api/providers/{pid}/registries/r2/repositories");
    let (status, _) = send(&ctx.app, "GET", &other, Some(&ctx.viewer), None).await;
    assert_eq!(
        status,
        StatusCode::FORBIDDEN,
        "a registry grant stays on its registry"
    );

    let artifact = format!("{artifacts}/sha256:abc");
    let (status, _) = send(&ctx.app, "DELETE", &artifact, Some(&ctx.viewer), None).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "read does not allow delete");
    let (status, _) = send(&ctx.app, "GET", "/api/users", Some(&ctx.viewer), None).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "users are admin only");

    grant(
        &ctx,
        json!([{"provider_id": pid, "registry_id": "r1", "delete": true}]),
    )
    .await;
    let (status, me) = send(&ctx.app, "GET", "/api/me", Some(&ctx.viewer), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(me["grants"][0]["read"], true, "delete implies read");
    let (status, _) = send(&ctx.app, "DELETE", &artifact, Some(&ctx.viewer), None).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "granted delete");

    let (status, _) = send(
        &ctx.app,
        "DELETE",
        &format!("/api/providers/{pid}"),
        Some(&ctx.admin),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
}

#[tokio::test]
async fn oauth_login_then_refresh_on_provider_401() {
    let Some(ctx) = setup().await else {
        return;
    };
    Mock::given(method("GET"))
        .and(path(
            "/v2/oidc/provider/oidc-1/.well-known/openid-configuration",
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "authorization_endpoint": "https://console.vultr.example/oauth/authorize",
            "token_endpoint": format!("{}/v2/oidc/provider/oidc-1/token", ctx.vultr.uri()),
        })))
        .expect(1)
        .mount(&ctx.vultr)
        .await;
    Mock::given(method("POST"))
        .and(path("/v2/oidc/provider/oidc-1/token"))
        .and(header("authorization", "Basic Y2lkOmNz"))
        .and(body_string_contains("grant_type=authorization_code"))
        .and(body_string_contains("code=the-code"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "access_token": "at-1", "refresh_token": "rt-1", "expires_in": 3600
        })))
        .mount(&ctx.vultr)
        .await;
    Mock::given(method("POST"))
        .and(path("/v2/oidc/provider/oidc-1/token"))
        .and(header("authorization", "Basic Y2lkOmNz"))
        .and(body_string_contains("grant_type=refresh_token"))
        .and(body_string_contains("refresh_token=rt-1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "access_token": "at-2", "expires_in": 3600
        })))
        .expect(1)
        .mount(&ctx.vultr)
        .await;
    // at-1 works for the verify right after login, then is revoked.
    Mock::given(method("GET"))
        .and(path("/v2/registries"))
        .and(header("authorization", "Bearer at-1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"registries": []})))
        .up_to_n_times(1)
        .mount(&ctx.vultr)
        .await;
    Mock::given(method("GET"))
        .and(path("/v2/registries"))
        .and(header("authorization", "Bearer at-1"))
        .respond_with(ResponseTemplate::new(401))
        .mount(&ctx.vultr)
        .await;
    Mock::given(method("GET"))
        .and(path("/v2/registries"))
        .and(header("authorization", "Bearer at-2"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "registries": [{"id": "r9", "name": "after-refresh"}]
        })))
        .mount(&ctx.vultr)
        .await;

    let new = json!({"name": "oauth", "kind": "vultr", "auth_method": "oauth2"});
    let (status, provider) = send(
        &ctx.app,
        "POST",
        "/api/providers",
        Some(&ctx.admin),
        Some(new),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(provider["connected"], false);
    let pid = provider["id"].as_str().unwrap().to_owned();

    let (status, _) = send(
        &ctx.app,
        "GET",
        &format!("/api/providers/{pid}/registries"),
        Some(&ctx.admin),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "not connected yet");

    let (status, start) = send(
        &ctx.app,
        "POST",
        &format!("/api/providers/{pid}/oauth/start"),
        Some(&ctx.admin),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let authorize = url::Url::parse(start["authorize_url"].as_str().unwrap()).unwrap();
    let q: std::collections::HashMap<String, String> =
        authorize.query_pairs().into_owned().collect();
    assert_eq!(q["code_challenge_method"], "S256");
    assert_eq!(q["client_id"], "cid");
    assert!(
        start["authorize_url"]
            .as_str()
            .unwrap()
            .starts_with("https://console.vultr.example/oauth/authorize?"),
        "browser goes to the discovered consent screen"
    );
    let state = q["state"].clone();

    let cb = json!({"code": "the-code", "state": state});
    let (status, connected) = send(
        &ctx.app,
        "POST",
        "/api/oauth/callback",
        Some(&ctx.admin),
        Some(cb.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{connected}");
    assert_eq!(connected["connected"], true);
    let (status, _) = send(
        &ctx.app,
        "POST",
        "/api/oauth/callback",
        Some(&ctx.admin),
        Some(cb),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "state is single use");

    grant(&ctx, json!([{"provider_id": pid, "read": true}])).await;
    let (status, list) = send(
        &ctx.app,
        "GET",
        &format!("/api/providers/{pid}/registries"),
        Some(&ctx.viewer),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{list}");
    assert_eq!(list["items"][0]["name"], "after-refresh");

    send(
        &ctx.app,
        "DELETE",
        &format!("/api/providers/{pid}"),
        Some(&ctx.admin),
        None,
    )
    .await;
}

#[tokio::test]
async fn oauth_callback_follows_the_domain_the_login_started_on() {
    let Some(ctx) = setup_with(
        true,
        "https://a.example/oauth/callback, https://b.example/oauth/callback",
    )
    .await
    else {
        return;
    };
    Mock::given(method("GET"))
        .and(path(
            "/v2/oidc/provider/oidc-1/.well-known/openid-configuration",
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "authorization_endpoint": "https://console.vultr.example/oauth/authorize",
            "token_endpoint": format!("{}/v2/oidc/provider/oidc-1/token", ctx.vultr.uri()),
        })))
        .mount(&ctx.vultr)
        .await;
    Mock::given(method("POST"))
        .and(path("/v2/oidc/provider/oidc-1/token"))
        .and(body_string_contains(
            "redirect_url=https%3A%2F%2Fb.example%2Foauth%2Fcallback",
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "access_token": "at-b", "refresh_token": "rt-b", "expires_in": 3600
        })))
        .expect(1)
        .mount(&ctx.vultr)
        .await;
    Mock::given(method("GET"))
        .and(path("/v2/registries"))
        .and(header("authorization", "Bearer at-b"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"registries": []})))
        .mount(&ctx.vultr)
        .await;

    let (_, config) = send(
        &ctx.app,
        "GET",
        "/api/oauth/config?origin=https://a.example",
        Some(&ctx.admin),
        None,
    )
    .await;
    assert_eq!(config["redirect_uri"], "https://a.example/oauth/callback");
    assert_eq!(config["redirect_uris"].as_array().unwrap().len(), 2);
    let (_, config) = send(
        &ctx.app,
        "GET",
        "/api/oauth/config?origin=https://c.example",
        Some(&ctx.admin),
        None,
    )
    .await;
    assert_eq!(config["redirect_uri"], Value::Null, "unlisted domain");

    let new = json!({"name": "two-domains", "kind": "vultr", "auth_method": "oauth2"});
    let (_, provider) = send(
        &ctx.app,
        "POST",
        "/api/providers",
        Some(&ctx.admin),
        Some(new),
    )
    .await;
    let pid = provider["id"].as_str().unwrap().to_owned();
    let start_uri = format!("/api/providers/{pid}/oauth/start");

    for origin in [None, Some("https://evil.example")] {
        let (status, body) =
            send_from(&ctx.app, origin, "POST", &start_uri, Some(&ctx.admin), None).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{origin:?}: {body}");
    }

    let (status, start) = send_from(
        &ctx.app,
        Some("https://b.example"),
        "POST",
        &start_uri,
        Some(&ctx.admin),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{start}");
    let authorize = url::Url::parse(start["authorize_url"].as_str().unwrap()).unwrap();
    let q: std::collections::HashMap<String, String> =
        authorize.query_pairs().into_owned().collect();
    assert_eq!(q["redirect_uri"], "https://b.example/oauth/callback");

    // The callback page posts without caring which domain it is on; the
    // server repeats the URL stored with the login.
    let (status, connected) = send(
        &ctx.app,
        "POST",
        "/api/oauth/callback",
        Some(&ctx.admin),
        Some(json!({"code": "c", "state": q["state"]})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{connected}");
    assert_eq!(connected["connected"], true);

    send(
        &ctx.app,
        "DELETE",
        &format!("/api/providers/{pid}"),
        Some(&ctx.admin),
        None,
    )
    .await;
}

#[tokio::test]
async fn oauth2_providers_need_the_server_client() {
    let Some(ctx) = setup_with_oauth_client(false).await else {
        return;
    };
    let (status, config) = send(&ctx.app, "GET", "/api/oauth/config", Some(&ctx.admin), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(config["enabled"], false);

    let new = json!({"name": "oauth", "kind": "vultr", "auth_method": "oauth2"});
    let (status, body) = send(
        &ctx.app,
        "POST",
        "/api/providers",
        Some(&ctx.admin),
        Some(new),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(body["error"]
        .as_str()
        .unwrap()
        .contains("VULTR_OIDC_PROVIDER"));
}

#[tokio::test]
async fn oauth_config_never_carries_the_client_secret() {
    let Some(ctx) = setup().await else {
        return;
    };
    let (status, config) = send(
        &ctx.app,
        "GET",
        "/api/oauth/config",
        Some(&ctx.viewer),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(config["enabled"], true);
    assert!(!config.to_string().contains("\"cs\""));
}

#[tokio::test]
async fn provider_kinds_say_which_auth_methods_this_server_can_use() {
    for configured in [false, true] {
        let Some(ctx) = setup_with_oauth_client(configured).await else {
            return;
        };
        let (status, kinds) = send(
            &ctx.app,
            "GET",
            "/api/provider-kinds",
            Some(&ctx.viewer),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        let vultr = &kinds[0];
        assert_eq!(vultr["kind"], "vultr");
        assert_eq!(kinds[1]["kind"], "docker_hub");
        assert_eq!(kinds[1]["account_label"], "Docker ID");
        assert_eq!(
            kinds[1]["auth_methods"],
            json!([{"method": "api_key", "label": "Access token", "available": true}])
        );
        assert_eq!(vultr["short_name"], "Vultr");
        let methods = vultr["auth_methods"].as_array().unwrap();
        assert_eq!(
            methods[0],
            json!({"method": "api_key", "label": "API key", "available": true})
        );
        assert_eq!(
            methods[1],
            json!({"method": "oauth2", "label": "OAuth2", "available": configured})
        );
        let zot = &kinds[2];
        assert_eq!(zot["kind"], "zot");
        assert_eq!(zot["takes_endpoint"], true);
        assert_eq!(
            zot["auth_methods"][1],
            json!({"method": "anonymous", "label": "Anonymous", "available": true})
        );
        assert_eq!(kinds[3]["kind"], "oci");
        assert!(!kinds.to_string().contains("\"cs\""));
    }
}

#[tokio::test]
async fn an_anonymous_zot_registry_is_checked_then_browsed_newest_first() {
    let Some(ctx) = setup().await else {
        return;
    };
    // The mock stands in for zot at the provider's endpoint.
    Mock::given(method("GET"))
        .and(path("/v2/"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({})))
        .mount(&ctx.vultr)
        .await;
    Mock::given(method("POST"))
        .and(path("/v2/_zot/ext/search"))
        .and(body_string_contains("RepoListWithNewestImage"))
        .respond_with(ResponseTemplate::new(200).set_body_json(
            json!({"data": {"RepoListWithNewestImage": {
                "Page": {"TotalCount": 2},
                "Results": [
                    {"Name": "old/app", "LastUpdated": "2026-01-01T00:00:00Z", "DownloadCount": 4},
                    {"Name": "new/app", "LastUpdated": "2026-11-30T00:00:00Z", "DownloadCount": 1}
                ]
            }}}),
        ))
        .mount(&ctx.vultr)
        .await;

    let bad = json!({"name": "zot", "kind": "zot", "auth_method": "anonymous", "endpoint": "https://x/v2/"});
    let (status, _) = send(
        &ctx.app,
        "POST",
        "/api/providers",
        Some(&ctx.admin),
        Some(bad),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::BAD_REQUEST,
        "endpoint is the origin only"
    );
    let new = json!({"name": "zot", "kind": "zot", "auth_method": "anonymous", "endpoint": ctx.vultr.uri()});
    let (status, p) = send(
        &ctx.app,
        "POST",
        "/api/providers",
        Some(&ctx.admin),
        Some(new),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{p}");
    assert_eq!(p["connected"], true);
    assert_eq!(p["capabilities"]["delete_repositories"], false);
    let pid = p["id"].as_str().unwrap().to_owned();

    let (_, regs) = send(
        &ctx.app,
        "GET",
        &format!("/api/providers/{pid}/registries"),
        Some(&ctx.admin),
        None,
    )
    .await;
    assert_eq!(regs["items"][0]["id"], "default");
    let (status, repos) = send(
        &ctx.app,
        "GET",
        &format!("/api/providers/{pid}/registries/default/repositories"),
        Some(&ctx.admin),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{repos}");
    assert_eq!(repos["items"][0]["name"], "new/app");
    assert_eq!(repos["items"][1]["pull_count"], 4);

    send(
        &ctx.app,
        "DELETE",
        &format!("/api/providers/{pid}"),
        Some(&ctx.admin),
        None,
    )
    .await;
}

#[tokio::test]
async fn docker_hub_provider_browses_namespaces_read_only() {
    let Some(ctx) = setup().await else {
        return;
    };
    Mock::given(method("POST"))
        .and(path("/v2/auth/token"))
        .and(body_string_contains("\"identifier\":\"me\""))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"access_token": "hub-jwt"})))
        .mount(&ctx.vultr)
        .await;
    Mock::given(method("GET"))
        .and(path("/v2/namespaces/me/repositories"))
        .and(header("authorization", "Bearer hub-jwt"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "count": 1, "next": null, "previous": null,
            "results": [{"name": "app", "namespace": "me", "pull_count": 3}]
        })))
        .mount(&ctx.vultr)
        .await;

    // The Docker ID is required.
    let missing = json!({"name": "hub", "kind": "docker_hub", "auth_method": "api_key", "api_key": "dckr_pat_x"});
    let (status, _) = send(
        &ctx.app,
        "POST",
        "/api/providers",
        Some(&ctx.admin),
        Some(missing),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let new = json!({"name": "hub", "kind": "docker_hub", "auth_method": "api_key", "api_key": "dckr_pat_x",
        "account": "me", "namespaces": ["MyOrg"]});
    let (status, provider) = send(
        &ctx.app,
        "POST",
        "/api/providers",
        Some(&ctx.admin),
        Some(new),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{provider}");
    assert_eq!(provider["account"], "me");
    assert_eq!(provider["namespaces"], json!(["myorg"]));
    assert_eq!(provider["capabilities"]["delete_images"], false);
    let pid = provider["id"].as_str().unwrap().to_owned();

    let (_, regs) = send(
        &ctx.app,
        "GET",
        &format!("/api/providers/{pid}/registries"),
        Some(&ctx.admin),
        None,
    )
    .await;
    let names: Vec<&str> = regs["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["me", "myorg"]);

    // A grant on one namespace lists only that namespace.
    grant(
        &ctx,
        json!([{"provider_id": pid, "registry_id": "me", "read": true}]),
    )
    .await;
    let (_, regs) = send(
        &ctx.app,
        "GET",
        &format!("/api/providers/{pid}/registries"),
        Some(&ctx.viewer),
        None,
    )
    .await;
    assert_eq!(regs["items"].as_array().unwrap().len(), 1);
    assert_eq!(regs["items"][0]["name"], "me");

    let (status, repos) = send(
        &ctx.app,
        "GET",
        &format!("/api/providers/{pid}/registries/me/repositories"),
        Some(&ctx.viewer),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{repos}");
    assert_eq!(repos["items"][0]["name"], "me/app");

    let (status, _) = send(
        &ctx.app,
        "DELETE",
        &format!("/api/providers/{pid}/registries/me/repositories/app/artifacts/sha256%3Aabc"),
        Some(&ctx.admin),
        None,
    )
    .await;
    assert!(
        status.is_client_error(),
        "Docker Hub deletes are refused, got {status}"
    );

    let (status, _) = send(
        &ctx.app,
        "DELETE",
        &format!("/api/providers/{pid}"),
        Some(&ctx.admin),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
}

#[tokio::test]
async fn users_are_managed_by_admins_and_the_last_admin_stays() {
    let Some(ctx) = setup().await else {
        return;
    };
    let name = format!("u-{}", uuid::Uuid::new_v4());
    let (status, _) = send(
        &ctx.app,
        "POST",
        "/api/users",
        Some(&ctx.admin),
        Some(json!({"username": name, "password": "short"})),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "password too short");
    let (status, user) = send(
        &ctx.app,
        "POST",
        "/api/users",
        Some(&ctx.admin),
        Some(json!({"username": name, "password": "long-enough"})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{user}");
    assert_eq!(user["role"], "user");
    assert!(
        !user.to_string().contains("argon2"),
        "no password hash in the view"
    );
    let uid = user["id"].as_str().unwrap().to_owned();

    let (status, _) = send(
        &ctx.app,
        "PUT",
        &format!("/api/users/{uid}"),
        Some(&ctx.viewer),
        Some(json!({"role": "admin"})),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "users cannot promote anyone");

    let (status, list) = send(&ctx.app, "GET", "/api/users", Some(&ctx.admin), None).await;
    assert_eq!(status, StatusCode::OK);
    let admins: Vec<String> = list
        .as_array()
        .unwrap()
        .iter()
        .filter(|u| u["role"] == "admin")
        .map(|u| u["id"].as_str().unwrap().to_owned())
        .collect();
    if admins.len() == 1 {
        let (status, _) = send(
            &ctx.app,
            "PUT",
            &format!("/api/users/{}", admins[0]),
            Some(&ctx.admin),
            Some(json!({"role": "user"})),
        )
        .await;
        assert_eq!(
            status,
            StatusCode::CONFLICT,
            "the last admin keeps the role"
        );
    }

    let (status, _) = send(
        &ctx.app,
        "DELETE",
        &format!("/api/users/{uid}"),
        Some(&ctx.admin),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
}

#[tokio::test]
async fn the_audit_trail_records_logins_changes_and_refusals() {
    let Some(ctx) = setup().await else {
        return;
    };
    Mock::given(method("GET"))
        .and(path("/v2/registries"))
        .and(header("authorization", "Bearer audit-key-9876"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"registries": []})))
        .mount(&ctx.vultr)
        .await;
    Mock::given(method("DELETE"))
        .and(path("/v2/registry/r1/repository/team%2Fapp"))
        .respond_with(ResponseTemplate::new(204))
        .expect(1)
        .mount(&ctx.vultr)
        .await;
    let (_, me) = send(&ctx.app, "GET", "/api/me", Some(&ctx.viewer), None).await;
    let viewer = me["username"].as_str().unwrap().to_owned();
    let stranger = format!("nobody-{}", uuid::Uuid::new_v4());

    let wrong = json!({ "username": viewer, "password": "not-the-password" });
    let (status, _) = send(&ctx.app, "POST", "/auth/login", None, Some(wrong)).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let unknown = json!({ "username": stranger, "password": "x" });
    send(&ctx.app, "POST", "/auth/login", None, Some(unknown)).await;

    let name = format!("audit-{}", uuid::Uuid::new_v4());
    let new = json!({"name": name, "kind": "vultr", "auth_method": "api_key", "api_key": "audit-key-9876"});
    let (status, provider) = send(
        &ctx.app,
        "POST",
        "/api/providers",
        Some(&ctx.admin),
        Some(new),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{provider}");
    let pid = provider["id"].as_str().unwrap();
    grant(
        &ctx,
        json!([{"provider_id": pid, "registry_id": "r1", "read": true}]),
    )
    .await;
    let repo = format!("/api/providers/{pid}/registries/r1/repositories/team%2Fapp");
    let (status, _) = send(&ctx.app, "DELETE", &repo, Some(&ctx.viewer), None).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    grant(
        &ctx,
        json!([{"provider_id": pid, "registry_id": "r1", "delete": true}]),
    )
    .await;
    let (status, _) = send(&ctx.app, "DELETE", &repo, Some(&ctx.viewer), None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = send(&ctx.app, "POST", "/api/logout", Some(&ctx.viewer), None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = send(
        &ctx.app,
        "DELETE",
        &format!("/api/providers/{pid}"),
        Some(&ctx.admin),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    let (status, _) = send(&ctx.app, "GET", "/api/audit", Some(&ctx.viewer), None).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "the trail is for admins");

    let (status, page) = send(
        &ctx.app,
        "GET",
        &format!("/api/audit?user={viewer}"),
        Some(&ctx.admin),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{page}");
    let actions: Vec<(&str, &str)> = page["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| {
            (
                e["action"].as_str().unwrap(),
                e["outcome"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        actions,
        [
            ("logout", "success"),
            ("repository.delete", "success"),
            ("repository.delete", "denied"),
            ("login", "failure"),
            ("login", "success"),
        ],
        "newest first"
    );
    let deleted = &page["items"][1];
    assert_eq!(deleted["target"], "team/app");
    assert_eq!(deleted["provider_name"], name.as_str());
    assert_eq!(deleted["registry_id"], "r1");
    assert_eq!(deleted["status"], 204);
    assert_eq!(page["items"][2]["error"], "you have no delete access here");
    assert_eq!(page["items"][3]["detail"]["reason"], "wrong password");

    let (_, page) = send(
        &ctx.app,
        "GET",
        &format!("/api/audit?user={stranger}"),
        Some(&ctx.admin),
        None,
    )
    .await;
    assert_eq!(page["items"][0]["detail"]["reason"], "unknown user");
    assert_eq!(page["items"][0]["user_id"], Value::Null);

    // The provider is gone, but its entries keep its name.
    let (_, page) = send(
        &ctx.app,
        "GET",
        &format!("/api/audit?q={name}&action=provider."),
        Some(&ctx.admin),
        None,
    )
    .await;
    let names: Vec<&str> = page["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["action"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["provider.delete", "provider.create"]);
    assert_eq!(page["items"][1]["detail"]["auth_method"], "api_key");
    assert!(
        !page.to_string().contains("audit-key-9876"),
        "key leaked: {page}"
    );

    let (_, first) = send(
        &ctx.app,
        "GET",
        &format!("/api/audit?user={viewer}&limit=2"),
        Some(&ctx.admin),
        None,
    )
    .await;
    let cursor = first["next_cursor"].as_str().unwrap();
    let (_, second) = send(
        &ctx.app,
        "GET",
        &format!("/api/audit?user={viewer}&limit=2&cursor={cursor}"),
        Some(&ctx.admin),
        None,
    )
    .await;
    assert_eq!(
        second["items"][0]["outcome"], "denied",
        "the next page goes on from the cursor"
    );
    let (status, _) = send(
        &ctx.app,
        "GET",
        "/api/audit?outcome=maybe",
        Some(&ctx.admin),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

/// A login through `app` from TCP peer `peer`, with extra headers.
async fn login_from(
    app: &Router,
    peer: &str,
    headers: &[(&str, &str)],
    username: &str,
    password: &str,
) -> StatusCode {
    let mut req = Request::builder()
        .method("POST")
        .uri("/auth/login")
        .header("content-type", "application/json");
    for (name, value) in headers {
        req = req.header(*name, *value);
    }
    let mut req = req
        .body(Body::from(
            json!({ "username": username, "password": password }).to_string(),
        ))
        .unwrap();
    let peer: std::net::SocketAddr = peer.parse().unwrap();
    req.extensions_mut()
        .insert(axum::extract::ConnectInfo(peer));
    app.clone().oneshot(req).await.unwrap().status()
}

#[tokio::test]
async fn the_audit_trail_names_the_client_behind_a_trusted_proxy() {
    let Ok(url) = std::env::var("TEST_DATABASE_URL") else {
        return;
    };
    let store = Store::connect(&url, 4, SecretBox::from_base64(KEY).unwrap())
        .await
        .unwrap();
    let name = format!("proxied-{}", uuid::Uuid::new_v4());
    store
        .create_user(&name, "proxied-pass", UserRole::User)
        .await
        .unwrap();
    let proxies = api::TrustedProxies::parse("192.168.0.0/16").unwrap();
    let state = AppState::new(store, "jwt-secret", 3600, VultrConfig::default(), None)
        .unwrap()
        .with_trusted_proxies(proxies);
    let app = api::router(state);
    let admin = login(&app, "admin", "admin").await;

    // Through the gateway pod: its X-Real-IP is the client.
    let status = login_from(
        &app,
        "192.168.1.112:40000",
        &[("x-real-ip", "198.51.100.4")],
        &name,
        "proxied-pass",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    // Straight to the server with a forged header: the peer is recorded.
    let status = login_from(
        &app,
        "203.0.113.9:40000",
        &[("x-real-ip", "198.51.100.66")],
        &name,
        "wrong",
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    let (status, page) = send(
        &app,
        "GET",
        &format!("/api/audit?user={name}"),
        Some(&admin),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{page}");
    let seen: Vec<(&str, &str)> = page["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| (e["outcome"].as_str().unwrap(), e["ip"].as_str().unwrap()))
        .collect();
    assert_eq!(
        seen,
        [("failure", "203.0.113.9"), ("success", "198.51.100.4")],
        "newest first"
    );
}
