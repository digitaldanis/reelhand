//! The Instagram channel against a small copy of Meta's API.

use axum::{
    Json, Router,
    extract::{Path, State},
    http::HeaderMap,
    routing::{get, post},
};
use chrono::{Duration as Age, Utc};
use reelhand::{
    channels::{Channel, instagram::Instagram},
    config::{InstagramConfig, Paths, Secrets},
    model::Source,
    store::Store,
};
use serde_json::{Value, json};
use std::{
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::sync::mpsc;

#[derive(Clone, Default)]
struct Meta {
    sent: Arc<Mutex<Vec<Value>>>,
    tokens: Arc<Mutex<Vec<String>>>,
}

impl Meta {
    fn note_token(&self, headers: &HeaderMap) {
        let token = headers["authorization"].to_str().unwrap().to_string();
        self.tokens.lock().unwrap().push(token);
    }
}

fn message(id: &str, from: &str, age_minutes: i64, text: &str) -> Value {
    // In the future of the first poll, so it counts as new.
    let time = Utc::now() - Age::minutes(age_minutes);
    json!({
        "id": id, "created_time": time.format("%Y-%m-%dT%H:%M:%S+0000").to_string(),
        "from": { "id": from, "username": "kim" }, "message": text
    })
}

async fn api() -> (String, Meta) {
    let meta = Meta::default();
    let app = Router::new()
        .route(
            "/v27.0/me",
            get(|| async { Json(json!({ "user_id": "1", "username": "agent" })) }),
        )
        .route(
            "/v27.0/me/conversations",
            get(|State(meta): State<Meta>, headers: HeaderMap| async move {
                meta.note_token(&headers);
                Json(json!({ "data": [{ "id": "c1", "updated_time": "now" }] }))
            }),
        )
        .route(
            "/v27.0/me/messages",
            post(
                |State(meta): State<Meta>, Json(body): Json<Value>| async move {
                    meta.sent.lock().unwrap().push(body);
                    Json(json!({ "recipient_id": "7", "message_id": "sent" }))
                },
            ),
        )
        .route(
            "/v27.0/{conversation}",
            get(|Path(id): Path<String>| async move {
                assert_eq!(id, "c1");
                let mut reel = message("m2", "7", -1, "");
                reel["shares"] =
                    json!({ "data": [{ "link": "https://www.instagram.com/reel/ABC/" }] });
                // Newest first, like the real one.
                Json(json!({ "messages": { "data": [
                    message("m4", "1", -3, "our own answer"),
                    message("m3", "7", -2, "build this"),
                    reel,
                    message("m1", "7", 60, "from before Reelhand"),
                ] } }))
            }),
        )
        .route(
            "/refresh_access_token",
            get(|| async { Json(json!({ "access_token": "fresh", "expires_in": 5184000 })) }),
        )
        .with_state(meta.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (base, meta)
}

#[tokio::test]
async fn polls_in_order_renews_the_token_and_answers() {
    let (api_base, meta) = api().await;
    let dir = tempfile::tempdir().unwrap();
    let paths = Paths {
        config_dir: dir.path().join("config"),
        data_dir: dir.path().join("data"),
    };
    let secrets = Secrets {
        instagram_token: Some("old".into()),
        ..Default::default()
    };
    secrets.save(&paths).unwrap();
    let config = InstagramConfig {
        api_base,
        ..Default::default()
    };
    let store = Arc::new(Store::open(paths.state()).unwrap());
    let http = reqwest::Client::new();
    let channel = Arc::new(Instagram::new(http, config, secrets, paths.clone(), store).unwrap());

    let (tx, mut rx) = mpsc::channel(8);
    let listening = tokio::spawn(channel.clone().listen(tx));
    let mut next = async || {
        tokio::time::timeout(Duration::from_secs(10), rx.recv())
            .await
            .expect("no message")
            .unwrap()
    };
    let reel = next().await;
    assert_eq!(reel.message_id, "m2");
    assert_eq!(
        reel.media,
        [Source::Link("https://www.instagram.com/reel/ABC/".into())]
    );
    let note = next().await;
    assert_eq!(
        (note.message_id.as_str(), note.text.as_str()),
        ("m3", "build this")
    );

    // Renewed before the first request, and saved for the next start.
    assert_eq!(meta.tokens.lock().unwrap()[0], "Bearer fresh");
    assert_eq!(
        Secrets::load(&paths).unwrap().instagram_token.as_deref(),
        Some("fresh")
    );

    let ids = channel.send_text("7", &"ü ".repeat(600)).await.unwrap();
    assert_eq!(ids.len(), 2);
    for body in meta.sent.lock().unwrap().iter() {
        assert_eq!(body["recipient"]["id"], "7");
        assert!(body["message"]["text"].as_str().unwrap().len() <= 1000);
    }
    listening.abort();
}
