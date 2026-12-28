//! InnerTube, the API behind YouTube Music. Anonymous, until the listener signs in to YouTube Music
//! in the settings. Then the web player asks in their name, and nothing else does.

use crate::account::Account;
use crate::error::CoreError;
use crate::library::Library;
use crate::services::Services;
use serde_json::{json, Value};
use std::sync::{Arc, OnceLock};
use std::time::Duration;
use tokio::sync::OnceCell;

const MUSIC: &str = "https://music.youtube.com/youtubei/v1";
const WEB_VERSION: &str = "1.20261201.01.00";
pub const WEB_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/136.0.0.0 Safari/537.36";
/// The Android Music version YouTube currently serves timed lyrics to.
const ANDROID_MUSIC: &str = "7.21.50";

/// Who asks. Browsing goes through the web player, streams through the client whose addresses
/// need neither a signature nor a token (web/docs/youtube-playback.md in the Wavly repository).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Identity {
    Web,
    AndroidMusic,
    Vision,
    VisionOld,
}

impl Identity {
    fn context(self) -> Value {
        match self {
            Self::Web => json!({"clientName": "WEB_REMIX", "clientVersion": WEB_VERSION}),
            Self::AndroidMusic => json!({
                "clientName": "ANDROID_MUSIC", "clientVersion": ANDROID_MUSIC, "clientFormFactor": "SMALL_FORM_FACTOR",
                "androidSdkVersion": 33, "osName": "Android", "osVersion": "13", "platform": "MOBILE",
            }),
            Self::Vision => json!({
                "clientName": "VISIONOS", "clientVersion": "0.1", "osName": "VISION_OS", "deviceMake": "Apple",
                "deviceModel": "RealityDevice14,1", "platform": "MOBILE",
            }),
            Self::VisionOld => json!({
                "clientName": "VISIONOS", "clientVersion": "1.02", "osName": "visionOS", "osVersion": "2.2.0.22N842",
                "deviceMake": "Apple", "deviceModel": "RealityDevice14,1",
            }),
        }
    }
    fn user_agent(self) -> String {
        match self {
            Self::Web => WEB_UA.into(),
            Self::AndroidMusic => format!("com.google.android.apps.youtube.music/{ANDROID_MUSIC} (Linux; U; Android 13) gzip"),
            Self::Vision | Self::VisionOld => {
                "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Safari/605.1.15".into()
            }
        }
    }
}

#[derive(Clone)]
pub struct ApiClient {
    http: reqwest::Client,
    visitor: Arc<OnceCell<String>>,
    pub library: Arc<Library>,
    pub account: Arc<Account>,
    pub services: Arc<Services>,
}

impl ApiClient {
    /// One client for the whole app, so connections and the visitor id are shared.
    pub fn shared() -> Self {
        static CLIENT: OnceLock<ApiClient> = OnceLock::new();
        CLIENT.get_or_init(|| {
            let library = Library::open_default();
            crate::artist_names::open(&library.file("artist_names.tsv"));
            Self::with_library(Arc::new(library))
        }).clone()
    }

    pub fn with_library(library: Arc<Library>) -> Self {
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .read_timeout(Duration::from_secs(20))
            .pool_max_idle_per_host(4)
            .build()
            .unwrap_or_default();
        let account = Arc::new(Account::open(&library.file("account.bin"), http.clone()));
        let services = Arc::new(Services::open(&library.file("services.bin"), http.clone()));
        Self { http, visitor: Default::default(), library, account, services }
    }

    pub fn http(&self) -> &reqwest::Client {
        &self.http
    }

    /// YouTube ties a session together with this id. Without one the stream client is refused.
    async fn visitor(&self) -> Result<&str, CoreError> {
        self.visitor
            .get_or_try_init(|| async {
                let v = self.send("visitor_id", Identity::Web, None, json!({})).await?;
                v.pointer("/responseContext/visitorData")
                    .and_then(Value::as_str)
                    .map(str::to_owned)
                    .ok_or_else(|| CoreError::Status { status: 200, body: "no visitor id".into() })
            })
            .await
            .map(String::as_str)
    }

    pub async fn call(&self, endpoint: &str, who: Identity, body: Value) -> Result<Value, CoreError> {
        let visitor = self.visitor().await?;
        self.send(endpoint, who, Some(visitor), body).await
    }

    async fn send(&self, endpoint: &str, who: Identity, visitor: Option<&str>, mut body: Value) -> Result<Value, CoreError> {
        let mut client = who.context();
        client["hl"] = "en".into();
        if let Some(visitor) = visitor {
            client["visitorData"] = visitor.into();
        }
        body["context"] = json!({ "client": client });
        let mut request = self
            .http
            .post(format!("{MUSIC}/{endpoint}?prettyPrint=false"))
            .header("User-Agent", who.user_agent());
        if who == Identity::Web {
            request = request.header("Origin", "https://music.youtube.com");
            if let Some((cookie, sign)) = self.services.youtube_headers() {
                request = request.header("Cookie", cookie).header("Authorization", sign).header("X-Goog-AuthUser", "0").header("X-Origin", "https://music.youtube.com");
            }
        }
        let response = check(request.json(&body).send().await?).await?;
        Ok(serde_json::from_slice(&response.bytes().await?)?)
    }

    pub async fn browse(&self, id: &str, params: Option<&str>) -> Result<Value, CoreError> {
        let mut body = json!({ "browseId": id });
        if let Some(params) = params.filter(|p| !p.is_empty()) {
            body["params"] = params.into();
        }
        self.call("browse", Identity::Web, body).await
    }

    pub async fn get_public_bytes(&self, url: &str) -> Result<Vec<u8>, CoreError> {
        let response = check(self.http.get(url).header("User-Agent", WEB_UA).send().await?).await?;
        Ok(response.bytes().await?.to_vec())
    }

    /// For lyrics: an answer or nothing, and not for long.
    pub async fn get_text(&self, url: &str, query: &[(&str, String)]) -> Option<String> {
        let request = self.http.get(url).query(query).header("User-Agent", "Wavly (https://github.com/Sekiyyyyy/Wavly)");
        let response = request.timeout(Duration::from_secs(8)).send().await.ok()?;
        response.status().is_success().then_some(())?;
        response.text().await.ok()
    }

    pub async fn get_json(&self, url: &str, query: &[(&str, String)]) -> Option<Value> {
        serde_json::from_str(&self.get_text(url, query).await?).ok()
    }
}

async fn check(response: reqwest::Response) -> Result<reqwest::Response, CoreError> {
    let status = response.status();
    if status.is_success() {
        return Ok(response);
    }
    Err(CoreError::Status { status: status.as_u16(), body: response.text().await.unwrap_or_default() })
}
