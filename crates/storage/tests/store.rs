//! Store against a real PostgreSQL. Skipped unless `TEST_DATABASE_URL` is set.

#![allow(clippy::unwrap_used, reason = "tests may unwrap")]

use domain::{AuthMethod, ProviderKind};
use storage::{ProviderAuth, ProviderProfile, SecretBox, Store};

const KEY: &str = "MDEyMzQ1Njc4OWFiY2RlZjAxMjM0NTY3ODlhYmNkZWY=";

async fn store() -> Option<Store> {
    let url = std::env::var("TEST_DATABASE_URL").ok()?;
    Some(
        Store::connect(&url, 2, SecretBox::from_base64(KEY).unwrap())
            .await
            .unwrap(),
    )
}

#[tokio::test]
async fn providers_keep_secrets_encrypted_and_oauth_states_are_single_use() {
    let Some(store) = store().await else {
        eprintln!("TEST_DATABASE_URL not set; skipping");
        return;
    };

    let p = store
        .create_provider(
            "key provider",
            ProviderKind::Vultr,
            &ProviderProfile::default(),
            &ProviderAuth::ApiKey {
                api_key: "ABCDEFGHIJKLMNOP1234".into(),
            },
        )
        .await
        .unwrap();
    assert!(p.connected);
    assert_eq!(p.secret_hint.as_deref(), Some("1234"));
    let creds = store.credentials(&p.id).await.unwrap();
    assert_eq!(creds.bearer.as_deref(), Some("ABCDEFGHIJKLMNOP1234"));

    let o = store
        .create_provider(
            "oauth provider",
            ProviderKind::Vultr,
            &ProviderProfile::default(),
            &ProviderAuth::Oauth2,
        )
        .await
        .unwrap();
    assert_eq!(o.auth_method, AuthMethod::Oauth2);
    assert!(!o.connected);

    store
        .create_oauth_state(
            &o.id,
            "state-1",
            "verifier-1",
            "https://b.example/oauth/callback",
            600,
        )
        .await
        .unwrap();
    let taken = store.take_oauth_state("state-1").await.unwrap().unwrap();
    assert_eq!(taken.provider_id, o.id);
    assert_eq!(taken.code_verifier, "verifier-1");
    assert_eq!(
        taken.redirect_uri.as_deref(),
        Some("https://b.example/oauth/callback")
    );
    assert!(store.take_oauth_state("state-1").await.unwrap().is_none());

    store
        .create_oauth_state(&o.id, "state-old", "v", "", -1)
        .await
        .unwrap();
    assert!(store.take_oauth_state("state-old").await.unwrap().is_none());

    store
        .save_tokens(&o.id, "at-1", Some("rt-1"), Some(1))
        .await
        .unwrap();
    store
        .save_tokens(&o.id, "at-2", None, Some(2))
        .await
        .unwrap();
    let creds = store.credentials(&o.id).await.unwrap();
    assert_eq!(creds.bearer.as_deref(), Some("at-2"));
    assert_eq!(
        creds.refresh_token.as_deref(),
        Some("rt-1"),
        "refresh token kept"
    );
    assert!(store.get_provider(&o.id).await.unwrap().connected);

    let switched = store
        .update_provider(
            &o.id,
            Some("renamed"),
            None,
            Some(&ProviderAuth::ApiKey {
                api_key: "NEWKEY99".into(),
            }),
        )
        .await
        .unwrap();
    assert_eq!(switched.name, "renamed");
    assert_eq!(switched.auth_method, AuthMethod::ApiKey);
    let creds = store.credentials(&o.id).await.unwrap();
    assert_eq!(creds.refresh_token, None, "old OAuth tokens dropped");

    store.delete_provider(&p.id).await.unwrap();
    store.delete_provider(&o.id).await.unwrap();
    assert!(store.get_provider(&p.id).await.is_err());
}

#[tokio::test]
async fn a_different_key_cannot_read_stored_secrets() {
    let Some(store) = store().await else {
        return;
    };
    let p = store
        .create_provider(
            "rotating",
            ProviderKind::Vultr,
            &ProviderProfile::default(),
            &ProviderAuth::ApiKey {
                api_key: "SECRETKEY".into(),
            },
        )
        .await
        .unwrap();
    let url = std::env::var("TEST_DATABASE_URL").unwrap();
    let other = SecretBox::from_base64("ZmVkY2JhOTg3NjU0MzIxMGZlZGNiYTk4NzY1NDMyMTA=").unwrap();
    let other_store = Store::connect(&url, 1, other).await.unwrap();
    assert!(other_store.credentials(&p.id).await.is_err());
    store.delete_provider(&p.id).await.unwrap();
}

#[tokio::test]
async fn docker_hub_providers_keep_their_account_and_namespaces() {
    let Some(store) = store().await else {
        return;
    };
    let p = store
        .create_provider(
            "hub",
            ProviderKind::DockerHub,
            &ProviderProfile {
                account: Some(" me ".into()),
                namespaces: vec!["MyOrg".into(), "myorg".into()],
                endpoint: None,
            },
            &ProviderAuth::ApiKey {
                api_key: "dckr_pat_x".into(),
            },
        )
        .await
        .unwrap();
    assert_eq!(p.kind, ProviderKind::DockerHub);
    assert_eq!(p.account.as_deref(), Some("me"));
    assert_eq!(p.namespaces, vec!["myorg"]);
    let creds = store.credentials(&p.id).await.unwrap();
    assert_eq!(creds.account.as_deref(), Some("me"));

    let renamed = store
        .update_provider(
            &p.id,
            None,
            Some(&ProviderProfile {
                account: Some("me".into()),
                namespaces: vec![],
                endpoint: None,
            }),
            None,
        )
        .await
        .unwrap();
    assert!(renamed.namespaces.is_empty());
    store.delete_provider(&p.id).await.unwrap();
}

#[tokio::test]
async fn anonymous_registries_are_connected_without_a_secret() {
    let Some(store) = store().await else {
        return;
    };
    let p = store
        .create_provider(
            "zot",
            ProviderKind::Zot,
            &ProviderProfile {
                account: None,
                namespaces: vec![],
                endpoint: Some("http://zot.local:5000/".into()),
            },
            &ProviderAuth::Anonymous,
        )
        .await
        .unwrap();
    assert_eq!(p.auth_method, AuthMethod::Anonymous);
    assert!(p.connected);
    assert_eq!(p.endpoint.as_deref(), Some("http://zot.local:5000"));
    let creds = store.credentials(&p.id).await.unwrap();
    assert_eq!(creds.bearer, None);
    assert_eq!(creds.endpoint.as_deref(), Some("http://zot.local:5000"));
    store.delete_provider(&p.id).await.unwrap();
}
