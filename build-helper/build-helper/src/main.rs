use axum::{extract::{Path, State}, http::{header, StatusCode}, response::{Html, IntoResponse}, routing::get, Router};
use std::{collections::HashMap, sync::Arc, time::{Duration, Instant}};
use tokio::sync::Mutex;

#[derive(Clone)]
struct App {
    http: reqwest::Client,
    cache: Arc<Mutex<HashMap<String, (Instant, String)>>>,
}

async fn uid(State(app): State<App>, Path(uid): Path<String>) -> Result<impl IntoResponse, (StatusCode, &'static str)> {
    if !(9..=10).contains(&uid.len()) || !uid.bytes().all(|b| b.is_ascii_digit()) {
        return Err((StatusCode::BAD_REQUEST, "Ungültige UID"));
    }
    let json = [(header::CONTENT_TYPE, "application/json")];
    // 5 Minuten zwischenspeichern, um Enka nicht zu überlasten
    if let Some((t, body)) = app.cache.lock().await.get(&uid) {
        if t.elapsed() < Duration::from_secs(300) {
            return Ok((json, body.clone()));
        }
    }
    let fail = (StatusCode::BAD_GATEWAY, "Enka ist nicht erreichbar");
    let res = app.http.get(format!("https://enka.network/api/uid/{uid}/")).send().await.map_err(|_| fail)?;
    if !res.status().is_success() {
        return Err((StatusCode::BAD_GATEWAY, "Enka hat die Anfrage abgelehnt (UID falsch, Wartung oder zu viele Anfragen)"));
    }
    let body = res.text().await.map_err(|_| fail)?;
    let mut cache = app.cache.lock().await;
    cache.retain(|_, (t, _)| t.elapsed() < Duration::from_secs(300));
    cache.insert(uid, (Instant::now(), body.clone()));
    Ok((json, body))
}

#[tokio::main]
async fn main() {
    let http = reqwest::Client::builder()
        .user_agent("genshin-build-helper/0.1")
        .timeout(Duration::from_secs(15))
        .build()
        .expect("HTTP-Client");
    let app = Router::new()
        .route("/", get(|| async { Html(include_str!("../static/index.html")) }))
        .route("/news.json", get(|| async { ([(header::CONTENT_TYPE, "application/json")], include_str!("../static/news.json")) }))
        .route("/api/uid/:uid", get(uid))
        .with_state(App { http, cache: Default::default() });
    let port = std::env::var("PORT").unwrap_or_else(|_| "3000".into());
    let listener = tokio::net::TcpListener::bind(format!("0.0.0.0:{port}")).await.expect("Port belegt");
    println!("Läuft auf http://localhost:{port}");
    axum::serve(listener, app).await.expect("Serverfehler");
}
