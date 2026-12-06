use crate::models::{now_secs, PersistedLibrary, SupabaseSession, SUPABASE_PUBLISHABLE_KEY, SUPABASE_URL};
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use rand::RngCore;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use url::Url;

const CALLBACK_PORT: u16 = 48219;

fn generate_pkce() -> (String, String) {
    let mut bytes = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut bytes);
    let verifier = URL_SAFE_NO_PAD.encode(bytes);
    let digest = Sha256::digest(verifier.as_bytes());
    let challenge = URL_SAFE_NO_PAD.encode(digest);
    (verifier, challenge)
}

fn parse_session_response(val: &Value, fallback_refresh: Option<&str>) -> Result<SupabaseSession, String> {
    let access_token = val
        .get("access_token")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let refresh_token = val
        .get("refresh_token")
        .and_then(|v| v.as_str())
        .or(fallback_refresh)
        .unwrap_or("")
        .to_string();
    if access_token.is_empty() {
        let msg = val
            .get("error_description")
            .or_else(|| val.get("msg"))
            .or_else(|| val.get("error"))
            .and_then(|v| v.as_str())
            .unwrap_or("Supabase auth failed");
        return Err(msg.to_string());
    }
    let expires_in = val.get("expires_in").and_then(|v| v.as_u64()).unwrap_or(3600);
    let user = val.get("user").unwrap_or(&Value::Null);
    let user_id = user.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let email = user.get("email").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let meta = user.get("user_metadata").unwrap_or(&Value::Null);
    let name = meta
        .get("full_name")
        .or_else(|| meta.get("name"))
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .unwrap_or_else(|| {
            email
                .split('@')
                .next()
                .unwrap_or("Wavly Listener")
                .to_string()
        });
    let avatar_url = meta
        .get("avatar_url")
        .or_else(|| meta.get("picture"))
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string());

    Ok(SupabaseSession {
        access_token,
        refresh_token,
        expires_at: now_secs() + expires_in.saturating_sub(60),
        user_id,
        email,
        name,
        avatar_url,
    })
}

/// Launches the user's real browser (Chrome/Edge) to Supabase's official Google OAuth screen
/// ("Pilih akun — Lanjutkan ke Wavly") and captures the PKCE authorization code on
/// `http://127.0.0.1:48219/auth/callback` — zero WebView2 required.
pub async fn sign_in_with_google(http: &reqwest::Client) -> Result<SupabaseSession, String> {
    let (verifier, challenge) = generate_pkce();
    let redirect_uri = format!("http://127.0.0.1:{CALLBACK_PORT}/auth/callback");

    let listener = TcpListener::bind(("127.0.0.1", CALLBACK_PORT))
        .await
        .map_err(|e| format!("Port {CALLBACK_PORT} busy ({e}) — close other Wavly auth tabs and retry."))?;

    let mut auth_url = Url::parse(&format!("{SUPABASE_URL}/auth/v1/authorize"))
        .map_err(|e| e.to_string())?;
    auth_url
        .query_pairs_mut()
        .append_pair("provider", "google")
        .append_pair("redirect_to", &redirect_uri)
        .append_pair("code_challenge", &challenge)
        .append_pair("code_challenge_method", "s256");

    open::that(auth_url.as_str())
        .map_err(|e| format!("Could not open browser for Google sign-in: {e}"))?;

    // Wait up to 3 minutes for the browser to redirect back with `?code=...`
    let code = tokio::time::timeout(std::time::Duration::from_secs(180), async move {
        loop {
            let (mut stream, _) = listener.accept().await.map_err(|e| e.to_string())?;
            let mut buf = [0u8; 4096];
            let n = stream.read(&mut buf).await.unwrap_or(0);
            if n == 0 {
                continue;
            }
            let req_text = String::from_utf8_lossy(&buf[..n]);
            let first_line = req_text.lines().next().unwrap_or("");
            let path = first_line.split_whitespace().nth(1).unwrap_or("/");
            if !path.starts_with("/auth/callback") {
                let _ = stream
                    .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                    .await;
                continue;
            }
            let parsed = Url::parse(&format!("http://127.0.0.1:{CALLBACK_PORT}{path}"))
                .map_err(|e| e.to_string())?;
            let mut found_code: Option<String> = None;
            let mut found_err: Option<String> = None;
            for (k, v) in parsed.query_pairs() {
                if k == "code" {
                    found_code = Some(v.to_string());
                } else if k == "error_description" || k == "error" {
                    found_err = Some(v.to_string());
                }
            }

            let html = if found_code.is_some() {
                "<!doctype html><html><head><meta charset=utf-8><title>Wavly</title>\
                 <style>body{margin:0;height:100vh;display:grid;place-items:center;background:#09090d;color:#f4f4f8;\
                 font-family:system-ui,sans-serif;text-align:center}.card{padding:32px 40px;border-radius:20px;\
                 background:#14141e;border:1px solid rgba(255,255,255,.09)}h2{margin:0 0 8px;color:#fa2d55}</style></head>\
                 <body><div class=card><h2>Signed in to Wavly</h2><p>You can close this tab and return to Wavly.</p>\
                 <script>setTimeout(()=>window.close(),1200)</script></div></body></html>"
            } else {
                "<!doctype html><html><body style='background:#09090d;color:#fff;font-family:system-ui;padding:40px'>\
                 <h2>Sign-in cancelled or failed</h2><p>Please return to Wavly and try again.</p></body></html>"
            };
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                html.len(),
                html
            );
            let _ = stream.write_all(resp.as_bytes()).await;
            let _ = stream.flush().await;

            if let Some(c) = found_code {
                return Ok::<String, String>(c);
            }
            return Err(found_err.unwrap_or_else(|| "Google sign-in was cancelled".to_string()));
        }
    })
    .await
    .map_err(|_| "Sign-in timed out after 3 minutes.".to_string())??;

    // Exchange PKCE auth_code + code_verifier for user JWT + refresh_token
    let res = http
        .post(format!("{SUPABASE_URL}/auth/v1/token?grant_type=pkce"))
        .header("apikey", SUPABASE_PUBLISHABLE_KEY)
        .header("content-type", "application/json")
        .json(&json!({
            "auth_code": code,
            "code_verifier": verifier,
        }))
        .send()
        .await
        .map_err(|e| format!("Token exchange failed: {e}"))?;

    let val: Value = res.json().await.map_err(|e| e.to_string())?;
    parse_session_response(&val, None)
}

pub async fn refresh_if_needed(
    http: &reqwest::Client,
    session: &SupabaseSession,
) -> Result<SupabaseSession, String> {
    if now_secs() < session.expires_at {
        return Ok(session.clone());
    }
    let res = http
        .post(format!("{SUPABASE_URL}/auth/v1/token?grant_type=refresh_token"))
        .header("apikey", SUPABASE_PUBLISHABLE_KEY)
        .header("content-type", "application/json")
        .json(&json!({ "refresh_token": session.refresh_token }))
        .send()
        .await
        .map_err(|e| format!("Refresh failed: {e}"))?;
    let val: Value = res.json().await.map_err(|e| e.to_string())?;
    parse_session_response(&val, Some(&session.refresh_token))
}

pub async fn pull_library(
    http: &reqwest::Client,
    session: &SupabaseSession,
) -> Result<Option<PersistedLibrary>, String> {
    let url = format!(
        "{SUPABASE_URL}/rest/v1/user_libraries?user_id=eq.{}&select=data",
        session.user_id
    );
    let res = http
        .get(&url)
        .header("apikey", SUPABASE_PUBLISHABLE_KEY)
        .header("authorization", format!("Bearer {}", session.access_token))
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !res.status().is_success() {
        return Err(format!("Cloud pull HTTP {}", res.status().as_u16()));
    }
    let rows: Value = res.json().await.map_err(|e| e.to_string())?;
    let Some(first) = rows.as_array().and_then(|a| a.first()) else {
        return Ok(None);
    };
    let Some(data_val) = first.get("data") else {
        return Ok(None);
    };
    let lib: PersistedLibrary = serde_json::from_value(data_val.clone()).unwrap_or_default();
    Ok(Some(lib))
}

pub async fn push_library(
    http: &reqwest::Client,
    session: &SupabaseSession,
    lib: &PersistedLibrary,
) -> Result<(), String> {
    let url = format!("{SUPABASE_URL}/rest/v1/user_libraries");
    let res = http
        .post(&url)
        .header("apikey", SUPABASE_PUBLISHABLE_KEY)
        .header("authorization", format!("Bearer {}", session.access_token))
        .header("content-type", "application/json")
        .header("prefer", "resolution=merge-duplicates")
        .json(&json!({
            "user_id": session.user_id,
            "data": lib,
        }))
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !res.status().is_success() {
        return Err(format!("Cloud sync HTTP {}", res.status().as_u16()));
    }
    Ok(())
}
