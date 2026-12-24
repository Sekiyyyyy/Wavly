//! The Wavly account: signing in with Google, the library on every device, profiles, and playlists
//! with a link. The tables are those of `supabase/social_schema.sql`, shared with the phone and the
//! web (`supabaseSync.ts`, `social.ts`).

use crate::catalog::PlaylistPage;
use crate::error::CoreError;
use crate::library::Library;
use crate::secret;
use crate::user_data::{iso, now_ms};
use base64::{prelude::BASE64_URL_SAFE_NO_PAD, Engine};
use reqwest::Method;
use ring::rand::{SecureRandom, SystemRandom};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

const SUPABASE: &str = "https://rfzbapbrsirnvddklzuk.supabase.co";
/// Public by design. What it may read and write is up to the rules of each table.
const KEY: &str = "sb_publishable_mtjapOuo9DQK55r9a7Jd-Q_ar9JBPTO";
/// Where the web version lives. Links to songs, profiles and playlists open there.
pub const WEB: &str = "https://wavly.kyverse.my.id";
/// Where the site was until 1.17.3. Its links are still around.
const OLD_WEB: &str = "https://wavly-web.vercel.app";
/// The path of a link to the site.
pub fn own_link(link: &str) -> Option<&str> {
    link.strip_prefix(WEB).or_else(|| link.strip_prefix(OLD_WEB)).filter(|path| path.starts_with('/'))
}
/// The addresses the account server sends a signed-in browser back to.
const PORTS: std::ops::RangeInclusive<u16> = 48219..=48229;
/// Marks a playlist somebody shared.
pub const SHARED: &str = "wavly:playlist:shared.";

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Session {
    access: String,
    refresh: String,
    /// Seconds since 1970.
    expires: u64,
    pub id: String,
    pub email: String,
    pub name: String,
    pub avatar: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Profile {
    pub user_id: String,
    pub username: String,
    #[serde(deserialize_with = "nullable")]
    pub display_name: String,
    #[serde(deserialize_with = "nullable")]
    pub bio: String,
    #[serde(deserialize_with = "nullable")]
    pub avatar_url: String,
    #[serde(deserialize_with = "nullable")]
    pub banner_url: String,
    pub is_public: bool,
}
fn nullable<'de, D: serde::Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    Ok(Option::<String>::deserialize(d)?.unwrap_or_default())
}
impl Profile {
    pub fn name(&self) -> &str {
        if self.display_name.trim().is_empty() { &self.username } else { &self.display_name }
    }
}

/// A profile with everything its page shows.
#[derive(Clone, Debug, Default)]
pub struct ProfileView {
    pub profile: Profile,
    pub own: bool,
    pub followers: usize,
    pub following: Vec<Profile>,
    /// Whether the listener follows them.
    pub followed: bool,
    pub playlists: Vec<PlaylistPage>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trouble {
    SignedOut,
    Offline,
    Taken,
    BadName,
    Refused,
}
impl From<CoreError> for Trouble {
    fn from(e: CoreError) -> Self {
        match e {
            CoreError::Status { status: 401 | 403, .. } => Self::Refused,
            CoreError::Status { status: 409, .. } => Self::Taken,
            _ => Self::Offline,
        }
    }
}

#[derive(Default)]
struct Cloud {
    /// `updated_at` of the library as it was last seen.
    seen: String,
    /// What was in it then, so that it need not be read again to add a song.
    data: Value,
    /// Revision of the library here that is up there too.
    sent: Option<u64>,
}

pub struct Account {
    http: reqwest::Client,
    path: PathBuf,
    session: Mutex<Option<Session>>,
    /// A refresh token works once. Two refreshes at a time would sign the listener out.
    refreshing: tokio::sync::Mutex<()>,
    cloud: tokio::sync::Mutex<Cloud>,
}

/// Letters, digits, dots and underscores, as the table wants them.
pub fn username(raw: &str) -> String {
    raw.trim().to_lowercase().chars().filter(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '_')).take(24).collect()
}
fn random(len: usize) -> Vec<u8> {
    let mut bytes = vec![0; len];
    SystemRandom::new().fill(&mut bytes).expect("the system has random numbers");
    bytes
}
pub(crate) fn percent(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

impl Session {
    fn parse(v: &Value, old: &str) -> Option<Self> {
        let text = |v: &Value| v.as_str().map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned);
        let user = &v["user"];
        let meta = &user["user_metadata"];
        let email = text(&user["email"]).unwrap_or_default();
        Some(Self {
            access: text(&v["access_token"])?,
            refresh: text(&v["refresh_token"]).or_else(|| Some(old.to_owned()).filter(|s| !s.is_empty()))?,
            expires: now_ms() / 1000 + v["expires_in"].as_u64().unwrap_or(3600).saturating_sub(60).max(60),
            id: text(&user["id"])?,
            name: text(&meta["full_name"]).or_else(|| text(&meta["name"])).unwrap_or_else(|| email.split('@').next().unwrap_or_default().into()),
            avatar: text(&meta["avatar_url"]).or_else(|| text(&meta["picture"])),
            email,
        })
    }
}

impl Account {
    pub fn open(path: &Path, http: reqwest::Client) -> Self {
        Self { http, path: path.into(), session: Mutex::new(secret::load(path)), refreshing: Default::default(), cloud: Default::default() }
    }
    pub fn session(&self) -> Option<Session> {
        self.session.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
    fn keep(&self, session: Option<Session>) {
        match &session {
            Some(s) => { secret::save(&self.path, s); }
            None => { let _ = std::fs::remove_file(&self.path); }
        }
        *self.session.lock().unwrap_or_else(|e| e.into_inner()) = session
    }
    pub fn sign_out(&self) {
        self.keep(None)
    }

    async fn token(&self, grant: &str, body: Value) -> Result<Value, CoreError> {
        let request = self.http.post(format!("{SUPABASE}/auth/v1/token?grant_type={grant}")).header("apikey", KEY).json(&body);
        let response = request.send().await?;
        let status = response.status();
        if !status.is_success() {
            return Err(CoreError::Status { status: status.as_u16(), body: response.text().await.unwrap_or_default() });
        }
        Ok(serde_json::from_slice(&response.bytes().await?)?)
    }

    /// Opens the browser with `open` and waits until Google sends it back here.
    pub async fn sign_in(&self, open: impl FnOnce(String)) -> Result<(), Trouble> {
        let mut listener = None;
        for port in PORTS {
            if let Ok(l) = tokio::net::TcpListener::bind(("127.0.0.1", port)).await {
                listener = Some((l, port));
                break;
            }
        }
        let (listener, port) = listener.ok_or(Trouble::Offline)?;
        let verifier = BASE64_URL_SAFE_NO_PAD.encode(random(32));
        let challenge = BASE64_URL_SAFE_NO_PAD.encode(ring::digest::digest(&ring::digest::SHA256, verifier.as_bytes()));
        let back = percent(&format!("http://127.0.0.1:{port}/auth/callback"));
        open(format!("{SUPABASE}/auth/v1/authorize?provider=google&redirect_to={back}&code_challenge={challenge}&code_challenge_method=s256"));
        let code = tokio::time::timeout(Duration::from_secs(300), callback(&listener)).await.ok().flatten().ok_or(Trouble::SignedOut)?;
        let v = self.token("pkce", json!({ "auth_code": code, "code_verifier": verifier })).await?;
        self.keep(Some(Session::parse(&v, "").ok_or(Trouble::Refused)?));
        *self.cloud.lock().await = Cloud::default();
        Ok(())
    }

    /// The session with a token that is still good.
    async fn fresh(&self) -> Result<Session, Trouble> {
        let _one = self.refreshing.lock().await;
        let s = self.session().ok_or(Trouble::SignedOut)?;
        if now_ms() / 1000 < s.expires {
            return Ok(s);
        }
        match self.token("refresh_token", json!({ "refresh_token": s.refresh })).await {
            Ok(v) => {
                let new = Session::parse(&v, &s.refresh).ok_or(Trouble::Offline)?;
                // The listener may have signed out meanwhile.
                self.session().ok_or(Trouble::SignedOut)?;
                self.keep(Some(new.clone()));
                Ok(new)
            }
            Err(CoreError::Status { status: 400 | 401, .. }) => {
                self.keep(None);
                Err(Trouble::SignedOut)
            }
            Err(_) => Err(Trouble::Offline),
        }
    }

    /// Asks a table. `token` is empty for what everybody may read.
    async fn rest(&self, method: Method, path: &str, token: &str, body: Option<Value>, prefer: &str) -> Result<Value, CoreError> {
        let mut request = self.http.request(method, format!("{SUPABASE}/rest/v1/{path}")).header("apikey", KEY).timeout(Duration::from_secs(20));
        if !token.is_empty() { request = request.bearer_auth(token) }
        if !prefer.is_empty() { request = request.header("Prefer", prefer) }
        if let Some(body) = body { request = request.json(&body) }
        let response = request.send().await?;
        let status = response.status();
        let bytes = response.bytes().await?;
        if !status.is_success() {
            return Err(CoreError::Status { status: status.as_u16(), body: String::from_utf8_lossy(&bytes).into_owned() });
        }
        Ok(if bytes.is_empty() { Value::Null } else { serde_json::from_slice(&bytes)? })
    }
    async fn read<T: serde::de::DeserializeOwned>(&self, path: &str) -> Result<Vec<T>, CoreError> {
        let token = self.fresh().await.map(|s| s.access).unwrap_or_default();
        let rows = self.rest(Method::GET, path, &token, None, "").await?;
        Ok(rows.as_array().map(|l| l.iter().filter_map(|r| serde_json::from_value(r.clone()).ok()).collect()).unwrap_or_default())
    }

    // ----- the library -----

    /// Whether the library here has something the other devices have not got yet.
    pub fn behind(&self, library: &Library) -> bool {
        self.cloud.try_lock().is_ok_and(|c| c.sent != Some(library.revision()))
    }
    /// Brings the libraries together. Returns whether the one here changed. Unless `force`, it only
    /// asks for the date of the other one when nothing happened here.
    pub async fn sync(&self, library: &Library, force: bool) -> Result<bool, Trouble> {
        let mut cloud = self.cloud.lock().await;
        let s = self.fresh().await?;
        let row = format!("user_libraries?user_id=eq.{}&limit=1&select=", percent(&s.id));
        let dirty = cloud.sent != Some(library.revision());
        let mut same = false;
        if !force && !cloud.seen.is_empty() {
            let v = self.rest(Method::GET, &format!("{row}updated_at"), &s.access, None, "").await?;
            same = v[0]["updated_at"].as_str() == Some(&cloud.seen);
            if same && !dirty {
                return Ok(false);
            }
        }
        if !same {
            let mut v = self.rest(Method::GET, &format!("{row}data,updated_at"), &s.access, None, "").await?;
            cloud.seen = v[0]["updated_at"].as_str().unwrap_or_default().into();
            // There is no row before the first sync.
            cloud.data = v.pointer_mut("/0/data").map(Value::take).unwrap_or_default()
        }
        let merged = library.merge(&cloud.data, dirty && cloud.sent.is_some())?;
        if merged.differs || dirty && cloud.sent.is_some() {
            let body = json!({ "user_id": s.id, "data": &merged.data, "updated_at": iso(now_ms()) });
            let v = self.rest(Method::POST, "user_libraries?on_conflict=user_id&select=updated_at", &s.access, Some(body), "return=representation,resolution=merge-duplicates").await?;
            cloud.seen = v[0]["updated_at"].as_str().unwrap_or_default().into();
            cloud.data = merged.data
        }
        cloud.sent = Some(merged.revision);
        Ok(merged.changed)
    }

    // ----- profiles -----

    async fn profile_where(&self, filter: &str) -> Result<Option<Profile>, CoreError> {
        Ok(self.read(&format!("user_profiles?{filter}&select=*&limit=1")).await?.pop())
    }
    /// The own profile. The first visit makes one.
    pub async fn my_profile(&self) -> Result<Profile, Trouble> {
        let s = self.fresh().await?;
        if let Some(p) = self.profile_where(&format!("user_id=eq.{}", percent(&s.id))).await? {
            return Ok(p);
        }
        let short = |raw: &str| Some(username(raw)).filter(|u| u.len() >= 3);
        let id: String = s.id.chars().filter(|c| *c != '-').take(8).collect();
        let base = short(s.email.split('@').next().unwrap_or_default()).or_else(|| short(&s.name.replace(' ', "."))).unwrap_or_else(|| format!("wavly_{id}"));
        let other = format!("{}_{}", base.chars().take(19).collect::<String>(), id.chars().take(4).collect::<String>());
        for name in [base, other] {
            let new = Profile { user_id: s.id.clone(), display_name: s.name.clone(), username: name, avatar_url: s.avatar.clone().unwrap_or_default(), is_public: true, ..Default::default() };
            match self.write_profile(&s, &new).await {
                Err(Trouble::Taken) => continue,
                done => return done,
            }
        }
        Err(Trouble::Taken)
    }
    async fn write_profile(&self, s: &Session, p: &Profile) -> Result<Profile, Trouble> {
        let some = |s: &str| if s.is_empty() { Value::Null } else { s.into() };
        let body = json!({
            "user_id": s.id, "username": p.username, "display_name": p.name().trim().chars().take(48).collect::<String>(),
            "bio": p.bio.trim().chars().take(220).collect::<String>(), "avatar_url": some(&p.avatar_url), "banner_url": some(&p.banner_url),
            "is_public": p.is_public, "updated_at": iso(now_ms()),
        });
        let v = self.rest(Method::POST, "user_profiles?on_conflict=user_id", &s.access, Some(body), "return=representation,resolution=merge-duplicates").await?;
        serde_json::from_value(v[0].clone()).map_err(|_| Trouble::Offline)
    }
    pub async fn update_profile(&self, p: &Profile) -> Result<Profile, Trouble> {
        if !(3..=24).contains(&p.username.len()) || p.username != username(&p.username) || p.display_name.trim().is_empty() {
            return Err(Trouble::BadName);
        }
        let s = self.fresh().await?;
        self.write_profile(&s, p).await
    }
    /// The page of `name`, or of the listener when it is empty.
    pub async fn view(&self, name: &str) -> Result<ProfileView, Trouble> {
        let me = self.session().map(|s| s.id);
        let profile = if name.is_empty() {
            self.my_profile().await?
        } else {
            self.profile_where(&format!("username=ilike.{}", percent(&username(name).replace('_', "\\_")))).await?.ok_or(Trouble::BadName)?
        };
        #[derive(Deserialize)]
        struct Follower { follower_id: String }
        let id = percent(&profile.user_id);
        let to_them = format!("user_follows?following_id=eq.{id}&select=follower_id");
        let theirs = format!("shared_playlists?owner_id=eq.{id}&is_public=eq.true&select=*&order=updated_at.desc&limit=30");
        let (followers, following, playlists) = tokio::join!(self.read::<Follower>(&to_them), self.follows(&profile.user_id, false), self.rest(Method::GET, &theirs, "", None, ""));
        let followers = followers.unwrap_or_default();
        Ok(ProfileView {
            own: me.as_ref() == Some(&profile.user_id),
            followed: followers.iter().any(|f| Some(&f.follower_id) == me.as_ref()),
            followers: followers.len(),
            following: following.unwrap_or_default(),
            playlists: playlists.ok().and_then(|v| Some(v.as_array()?.iter().filter_map(|r| shared(r, profile.name())).collect())).unwrap_or_default(),
            profile,
        })
    }
    /// Who follows `id`, or whom they follow.
    pub async fn follows(&self, id: &str, followers: bool) -> Result<Vec<Profile>, Trouble> {
        let (mine, other) = if followers { ("following_id", "follower_id") } else { ("follower_id", "following_id") };
        let rows: Vec<Value> = self.read(&format!("user_follows?{mine}=eq.{}&select={other}&limit=100", percent(id))).await?;
        let ids: Vec<String> = rows.iter().filter_map(|r| r[other].as_str()).map(|id| format!("\"{id}\"")).collect();
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        Ok(self.read(&format!("user_profiles?user_id=in.({})&select=*", percent(&ids.join(",")))).await?)
    }
    pub async fn follow(&self, id: &str, on: bool) -> Result<(), Trouble> {
        let s = self.fresh().await?;
        if on {
            let body = json!({ "follower_id": s.id, "following_id": id });
            self.rest(Method::POST, "user_follows", &s.access, Some(body), "resolution=ignore-duplicates").await?;
        } else {
            self.rest(Method::DELETE, &format!("user_follows?follower_id=eq.{}&following_id=eq.{}", percent(&s.id), percent(id)), &s.access, None, "").await?;
        }
        Ok(())
    }
    /// People by name. Without one, those who were here last.
    pub async fn people(&self, query: &str) -> Result<Vec<Profile>, Trouble> {
        let q: String = query.trim().trim_start_matches('@').chars().filter(|c| !",*()\"\\".contains(*c)).collect();
        let filter = if q.is_empty() { String::new() } else { let q = percent(&q); format!("&or=(username.ilike.*{q}*,display_name.ilike.*{q}*)") };
        let me = self.session().map(|s| s.id);
        let mut list: Vec<Profile> = self.read(&format!("user_profiles?is_public=eq.true{filter}&select=*&order=updated_at.desc&limit=14")).await?;
        list.retain(|p| Some(&p.user_id) != me.as_ref());
        Ok(list)
    }

    // ----- playlists with a link -----

    /// Puts a playlist from here where everybody with its link can open it. Returns the link.
    pub async fn publish(&self, library: &Library, uri: &str) -> Result<String, Trouble> {
        // Its owner has a name on the page.
        self.my_profile().await?;
        let s = self.fresh().await?;
        let (id, known, mut row) = library.shared(uri).ok_or(Trouble::Refused)?;
        row["updated_at"] = iso(now_ms()).into();
        let mine = format!("owner_id=eq.{}&source_playlist_id=eq.{}", percent(&s.id), percent(&id));
        let there = self.rest(Method::GET, &format!("shared_playlists?{mine}&select=id&limit=1"), &s.access, None, "").await?;
        let link = if let Some(link) = there[0]["id"].as_str() {
            self.rest(Method::PATCH, &format!("shared_playlists?id=eq.{}", percent(link)), &s.access, Some(row), "return=minimal").await?;
            link.to_owned()
        } else {
            const LETTERS: &[u8] = b"abcdefghjkmnpqrstuvwxyz23456789";
            let link = known.unwrap_or_else(|| random(10).iter().map(|b| LETTERS[*b as usize % LETTERS.len()] as char).collect());
            (row["id"], row["owner_id"], row["source_playlist_id"]) = (link.clone().into(), s.id.clone().into(), id.into());
            self.rest(Method::POST, "shared_playlists", &s.access, Some(row), "return=minimal").await?;
            link
        };
        library.set_shared(uri, &link)?;
        Ok(format!("{WEB}/p/{link}"))
    }
    /// The playlist behind a link.
    pub async fn shared_playlist(&self, uri: &str) -> Result<PlaylistPage, CoreError> {
        let missing = || CoreError::Status { status: 404, body: "no such playlist".into() };
        let id = uri.strip_prefix(SHARED).ok_or_else(missing)?;
        let v: Vec<Value> = self.read(&format!("shared_playlists?id=eq.{}&select=*&limit=1", percent(id))).await?;
        let row = v.first().ok_or_else(missing)?;
        let owner = self.profile_where(&format!("user_id=eq.{}", percent(row["owner_id"].as_str().unwrap_or_default()))).await.ok().flatten();
        shared(row, owner.as_ref().map_or("", |p| p.name())).ok_or_else(missing)
    }
}
fn shared(row: &Value, owner: &str) -> Option<PlaylistPage> {
    let id = row["id"].as_str()?;
    // It must not pass for one of the listener.
    let owner = if owner == "You" { "" } else { owner };
    Library::shared_page(&format!("{SHARED}{id}"), row, owner)
}

/// Waits for the browser to come back, and tells it that it can be closed.
async fn callback(listener: &tokio::net::TcpListener) -> Option<String> {
    loop {
        let (mut stream, _) = listener.accept().await.ok()?;
        let mut head = vec![0; 8192];
        let read = tokio::time::timeout(Duration::from_secs(5), stream.read(&mut head)).await;
        let Ok(Ok(n)) = read else { continue };
        let head = String::from_utf8_lossy(&head[..n]).into_owned();
        // Browsers ask for an icon as well.
        let Some(query) = head.strip_prefix("GET /auth/callback").and_then(|r| r.split_whitespace().next()) else {
            let _ = stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await;
            continue;
        };
        let code = query.trim_start_matches('?').split('&').find_map(|p| p.strip_prefix("code=")).map(str::to_owned);
        let code = code.filter(|c| !c.is_empty() && c.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b)));
        let (title, line) = if code.is_some() { ("Signed in to Wavly", "You can close this tab and go back to Wavly.") } else { ("Sign-in cancelled", "Go back to Wavly to try again.") };
        let page = format!(
            "<!doctype html><meta charset=utf-8><title>Wavly</title><style>body{{margin:0;height:100vh;display:grid;place-items:center;background:#09090d;color:#f4f4f9;font-family:system-ui}}\
             div{{padding:32px 36px;border-radius:14px;background:#14141e;text-align:center}}h1{{margin:0 0 10px;font-size:20px}}p{{margin:0;color:#9a9ab2;font-size:14px}}</style><div><h1>{title}</h1><p>{line}</p></div>"
        );
        let _ = stream.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nCache-Control: no-store\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{page}", page.len()).as_bytes()).await;
        let _ = stream.shutdown().await;
        return code;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_fit_the_table() {
        assert_eq!(username(" @Some.One_25! "), "some.one_25");
        assert_eq!(username(&"a".repeat(40)).len(), 24);
        assert_eq!(percent("a b&c/é"), "a%20b%26c%2F%C3%A9");
    }

    #[tokio::test]
    async fn the_browser_brings_the_code_back() {
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let at = listener.local_addr().unwrap();
        let ask = move |path: &'static str| async move {
            let mut s = tokio::net::TcpStream::connect(at).await.unwrap();
            s.write_all(format!("GET {path} HTTP/1.1\r\nHost: x\r\n\r\n").as_bytes()).await.unwrap();
            let mut out = String::new();
            s.read_to_string(&mut out).await.unwrap();
            out
        };
        let browser = tokio::spawn(async move { (ask("/favicon.ico").await, ask("/auth/callback?code=ab-12&x=1").await) });
        assert_eq!(callback(&listener).await.as_deref(), Some("ab-12"));
        let (icon, page) = browser.await.unwrap();
        assert!(icon.starts_with("HTTP/1.1 404") && page.contains("Signed in to Wavly"));
    }

    #[tokio::test]
    #[ignore = "needs the network"]
    async fn public_profiles_can_be_read_by_everybody() {
        let dir = tempfile::tempdir().unwrap();
        let a = Account::open(&dir.path().join("a.bin"), reqwest::Client::new());
        let people = a.people("").await.unwrap();
        println!("{} people", people.len());
        if let Some(p) = people.first() {
            let v = a.view(&p.username).await.unwrap();
            assert_eq!((&v.profile, v.own, v.followed), (p, false, false));
        }
        assert_eq!(a.view("nobody.has.this.name1").await.unwrap_err(), Trouble::BadName);
        assert_eq!(a.my_profile().await.unwrap_err(), Trouble::SignedOut);
    }

    #[test]
    fn a_session_needs_its_tokens() {
        let v = json!({ "access_token": "a", "refresh_token": "r", "expires_in": 3600, "user": { "id": "u", "email": "me@x.id", "user_metadata": { "avatar_url": "https://a/b" } } });
        let s = Session::parse(&v, "").unwrap();
        assert_eq!((s.name.as_str(), s.avatar.as_deref()), ("me", Some("https://a/b")));
        assert!(Session::parse(&json!({ "error": "x" }), "old").is_none());
    }
}
