//! Accounts at other services: their playlists to bring over, and where to report what was heard.
//! From `connectedAccounts.ts` and `accounts.rs` of the Tauri version.

use crate::account::percent;
use crate::catalog::Card;
use crate::client::WEB_UA;
use crate::import::{Found, Trouble};
use crate::matching::Wanted;
use crate::secret;
use crate::user_data::now_ms;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Service {
    YouTube,
    Spotify,
    Deezer,
    ListenBrainz,
    LastFm,
}
impl Service {
    pub const ALL: [Self; 5] = [Self::YouTube, Self::Spotify, Self::Deezer, Self::ListenBrainz, Self::LastFm];
    pub fn name(self) -> &'static str {
        match self {
            Self::YouTube => "YouTube Music",
            Self::Spotify => "Spotify",
            Self::Deezer => "Deezer",
            Self::ListenBrainz => "ListenBrainz",
            Self::LastFm => "Last.fm",
        }
    }
    pub fn color(self) -> u32 {
        match self {
            Self::YouTube => 0xff3b30,
            Self::Spotify => 0x1db954,
            Self::Deezer => 0xa238ff,
            Self::ListenBrainz => 0xeb743b,
            Self::LastFm => 0xe53935,
        }
    }
}

/// Somebody at a service.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Member {
    pub id: String,
    pub name: String,
    pub avatar: String,
    /// The cookies of YouTube, the token of ListenBrainz.
    pub secret: String,
    /// Reports what was heard to ListenBrainz.
    pub scrobble: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Members {
    youtube: Option<Member>,
    spotify: Option<Member>,
    deezer: Option<Member>,
    listenbrainz: Option<Member>,
    lastfm: Option<Member>,
}

/// A playlist at a service, before it is brought over.
#[derive(Clone, Debug, PartialEq)]
pub struct Offer {
    pub service: Service,
    pub id: String,
    pub title: String,
    pub detail: String,
    pub cover: String,
}

pub struct Services {
    http: reqwest::Client,
    path: PathBuf,
    members: Mutex<Members>,
}

fn text(v: &Value) -> String {
    v.as_str().unwrap_or_default().trim().to_owned()
}

impl Services {
    pub fn open(path: &Path, http: reqwest::Client) -> Self {
        Self { http, path: path.into(), members: Mutex::new(secret::load(path).unwrap_or_default()) }
    }
    fn slot(members: &mut Members, s: Service) -> &mut Option<Member> {
        match s {
            Service::YouTube => &mut members.youtube,
            Service::Spotify => &mut members.spotify,
            Service::Deezer => &mut members.deezer,
            Service::ListenBrainz => &mut members.listenbrainz,
            Service::LastFm => &mut members.lastfm,
        }
    }
    pub fn member(&self, s: Service) -> Option<Member> {
        Self::slot(&mut self.members.lock().unwrap_or_else(|e| e.into_inner()), s).clone()
    }
    pub fn set(&self, s: Service, member: Option<Member>) {
        let mut members = self.members.lock().unwrap_or_else(|e| e.into_inner());
        *Self::slot(&mut members, s) = member;
        secret::save(&self.path, &*members);
    }

    /// What a request of a signed-in YouTube Music carries.
    pub(crate) fn youtube_headers(&self) -> Option<(String, String)> {
        let cookie = self.member(Service::YouTube)?.secret;
        let id = sapisid(&cookie)?.to_owned();
        let at = now_ms() / 1000;
        let sum = ring::digest::digest(&ring::digest::SHA1_FOR_LEGACY_USE_ONLY, format!("{at} {id} https://music.youtube.com").as_bytes());
        let hex: String = sum.as_ref().iter().map(|b| format!("{b:02x}")).collect();
        Some((cookie, format!("SAPISIDHASH {at}_{hex}")))
    }

    async fn page(&self, url: &str) -> Result<String, Trouble> {
        let r = self.http.get(url).header("User-Agent", WEB_UA).timeout(Duration::from_secs(15)).send().await.map_err(|_| Trouble::Offline)?;
        match r.status().as_u16() {
            200..=299 => r.text().await.map_err(|_| Trouble::Offline),
            400..=499 => Err(Trouble::Closed),
            _ => Err(Trouble::Offline),
        }
    }
    async fn answer(&self, url: &str) -> Result<Value, Trouble> {
        serde_json::from_str(&self.page(url).await?).map_err(|_| Trouble::Offline)
    }

    /// Connects a service that only needs to know who one is there.
    pub async fn connect(&self, s: Service, who: &str, token: &str) -> Result<(), Trouble> {
        // A link to the profile will do as well.
        let who = who.trim().split(['?', '#']).next().unwrap_or_default().trim_end_matches('/');
        let who = who.rsplit('/').next().unwrap_or_default().trim_start_matches('@');
        if who.is_empty() {
            return Err(Trouble::Closed);
        }
        let member = match s {
            Service::Deezer => {
                let id: String = who.chars().filter(char::is_ascii_digit).collect();
                let v = self.answer(&format!("https://api.deezer.com/user/{id}")).await?;
                let id = v["id"].as_u64().ok_or(Trouble::Closed)?.to_string();
                Member { id, name: text(&v["name"]), avatar: text(&v["picture_medium"]), ..Default::default() }
            }
            Service::ListenBrainz => {
                self.answer(&format!("https://api.listenbrainz.org/1/user/{}/listen-count", percent(who))).await?;
                let token = token.trim().to_owned();
                if !token.is_empty() {
                    let check = self.http.get("https://api.listenbrainz.org/1/validate-token").header("Authorization", format!("Token {token}")).send().await;
                    let v: Value = check.map_err(|_| Trouble::Offline)?.json().await.map_err(|_| Trouble::Offline)?;
                    if v["valid"] != true { return Err(Trouble::Closed) }
                }
                Member { id: who.into(), name: format!("@{who}"), scrobble: !token.is_empty(), secret: token, ..Default::default() }
            }
            Service::LastFm => {
                self.page(&format!("https://www.last.fm/user/{}/loved", percent(who))).await?;
                Member { id: who.into(), name: format!("@{who}"), ..Default::default() }
            }
            Service::YouTube | Service::Spotify => return Err(Trouble::Closed),
        };
        self.set(s, Some(member));
        Ok(())
    }

    /// The playlists of the services that list them without a browser.
    pub async fn offers(&self, s: Service) -> Result<Vec<Offer>, Trouble> {
        let Some(m) = self.member(s) else { return Ok(Vec::new()) };
        let songs = |n: &Value| n.as_u64().map(|n| n.to_string()).unwrap_or_default();
        Ok(match s {
            Service::Deezer => {
                let v = self.answer(&format!("https://api.deezer.com/user/{}/playlists?limit=100", m.id)).await?;
                let list = v["data"].as_array().cloned().unwrap_or_default();
                list.iter().filter_map(|p| Some(Offer { service: s, id: p["id"].as_u64()?.to_string(), title: text(&p["title"]), detail: songs(&p["nb_tracks"]), cover: text(&p["picture_medium"]) })).collect()
            }
            Service::ListenBrainz => {
                let v = self.answer(&format!("https://api.listenbrainz.org/1/user/{}/playlists?count=50", percent(&m.id))).await?;
                let list = v["playlists"].as_array().cloned().unwrap_or_default();
                list.iter().map(|p| &p["playlist"]).filter_map(|p| Some(Offer { service: s, id: p["identifier"].as_str()?.rsplit('/').next()?.into(), title: text(&p["title"]), detail: String::new(), cover: String::new() })).collect()
            }
            Service::LastFm => vec![Offer { service: s, id: m.id, title: "Loved Tracks".into(), detail: String::new(), cover: String::new() }],
            Service::YouTube | Service::Spotify => Vec::new(),
        })
    }
    /// The songs of one of ListenBrainz or Last.fm. The others have links that `import` reads.
    pub async fn songs(&self, offer: &Offer) -> Result<Found, Trouble> {
        let wanted: Vec<Wanted> = if offer.service == Service::ListenBrainz {
            let v = self.answer(&format!("https://api.listenbrainz.org/1/playlist/{}", percent(&offer.id))).await?;
            let list = v["playlist"]["track"].as_array().cloned().unwrap_or_default();
            list.iter().map(|t| Wanted { title: text(&t["title"]), artist: text(&t["creator"]), album: text(&t["album"]), duration_ms: t["duration"].as_u64().unwrap_or(0) }).collect()
        } else {
            loved(&self.page(&format!("https://www.last.fm/user/{}/loved", percent(&offer.id))).await?)
        };
        let wanted: Vec<Wanted> = wanted.into_iter().filter(|w| !w.title.is_empty()).collect();
        if wanted.is_empty() { Err(Trouble::Empty) } else { Ok(Found { name: offer.title.clone(), wanted, ..Default::default() }) }
    }

    /// Tells ListenBrainz what plays, or once it was `heard` that it was.
    pub async fn scrobble(&self, title: &str, artist: &str, heard: bool) {
        let Some(m) = self.member(Service::ListenBrainz).filter(|m| m.scrobble && !m.secret.is_empty()) else { return };
        let mut listen = json!({ "track_metadata": { "artist_name": artist, "track_name": title } });
        if heard { listen["listened_at"] = (now_ms() / 1000).into() }
        let body = json!({ "listen_type": if heard { "single" } else { "playing_now" }, "payload": [listen] });
        // Music goes on whether this arrives or not.
        let _ = self.http.post("https://api.listenbrainz.org/1/submit-listens").header("Authorization", format!("Token {}", m.secret)).json(&body).send().await;
    }
}

/// The part of the cookies that signs a request.
pub fn sapisid(cookies: &str) -> Option<&str> {
    ["SAPISID", "__Secure-3PAPISID", "__Secure-1PAPISID"].iter().find_map(|name| cookies.split(';').find_map(|c| c.trim().strip_prefix(name)?.strip_prefix('=')).filter(|v| !v.is_empty()))
}

/// The songs on the page of loved tracks.
fn loved(html: &str) -> Vec<Wanted> {
    let link = |row: &str, class: &str| {
        let rest = &row[row.find(class)?..];
        let rest = &rest[rest.find("<a")?..];
        let rest = &rest[rest.find('>')? + 1..];
        Some(crate::import::unescape(rest[..rest.find("</a>")?].trim()))
    };
    let rows = html.split("chartlist-row").skip(1);
    rows.filter_map(|r| Some(Wanted { title: link(r, "chartlist-name")?, artist: link(r, "chartlist-artist").unwrap_or_default(), ..Default::default() })).collect()
}

/// A playlist card of YouTube Music as something to bring over.
pub fn youtube_offer(c: &Card) -> Option<Offer> {
    let id = c.uri.strip_prefix("wavly:playlist:VL")?;
    Some(Offer { service: Service::YouTube, id: id.into(), title: c.title.clone(), detail: String::new(), cover: c.art.pick(120).unwrap_or_default() })
}

// ----- Spotify, whose web player says it all to the page that hosts it -----

/// Who is signed in, from an answer to the web player.
pub fn spotify_member(v: &Value) -> Option<Member> {
    let p = v.pointer("/data/me/profile").filter(|p| p.is_object())?;
    let id = text(&p["username"]);
    let name = Some(text(&p["name"])).filter(|n| !n.is_empty()).unwrap_or_else(|| id.clone());
    let avatar = p.pointer("/avatar/sources").and_then(Value::as_array).and_then(|l| l.last()).map(|s| text(&s["url"])).unwrap_or_default();
    (!name.is_empty()).then(|| Member { id, name, avatar, ..Default::default() })
}
/// The library in the sidebar of the web player.
pub fn spotify_offers(v: &Value) -> Option<Vec<Offer>> {
    let items = v.pointer("/data/me/libraryV3/items")?.as_array()?;
    let mut out: Vec<Offer> = Vec::new();
    for item in items {
        let item = item.get("item").unwrap_or(item);
        let data = item.get("data").unwrap_or(item);
        let uri = Some(text(&item["_uri"])).filter(|u| !u.is_empty()).unwrap_or_else(|| text(&data["uri"]));
        let liked = data["__typename"] == "PseudoPlaylist" || uri.ends_with(":collection");
        let id = if liked { "liked" } else { uri.split("spotify:playlist:").nth(1).unwrap_or_default() };
        if id.is_empty() || out.iter().any(|o| o.id == id) { continue }
        let cover = data.pointer("/images/items/0/sources/0/url").map(text).unwrap_or_default();
        let owner = data.pointer("/ownerV2/data/name").map(text).unwrap_or_default();
        let detail = if liked { data["count"].as_u64().map(|n| n.to_string()).unwrap_or_default() } else { owner };
        let offer = Offer { service: Service::Spotify, id: id.into(), title: text(&data["name"]), detail, cover };
        if liked { out.insert(0, offer) } else if !offer.title.is_empty() { out.push(offer) }
    }
    Some(out)
}
/// Adds the songs of an answer to `found`. Returns how many there are in all.
pub fn spotify_songs(v: &Value, found: &mut Found) -> Option<usize> {
    let list = v.pointer("/data/playlistV2");
    let content = list.map(|l| &l["content"]).or_else(|| v.pointer("/data/me/library/tracks"))?;
    if let Some(list) = list {
        if found.name.is_empty() { found.name = text(&list["name"]) }
        if found.cover.is_none() { found.cover = list.pointer("/images/items/0/sources/0/url").and_then(Value::as_str).map(str::to_owned) }
    }
    for item in content["items"].as_array()? {
        let Some(t) = item.pointer("/itemV2/data").or_else(|| item.pointer("/track/data")) else { continue };
        let artists: Vec<String> = t.pointer("/artists/items").and_then(Value::as_array).map(|l| l.iter().map(|a| text(&a["profile"]["name"])).collect()).unwrap_or_default();
        let length = t.pointer("/trackDuration/totalMilliseconds").or_else(|| t.pointer("/duration/totalMilliseconds")).and_then(Value::as_u64).unwrap_or(0);
        let song = Wanted { title: text(&t["name"]), artist: artists.join(", "), album: text(&t["albumOfTrack"]["name"]), duration_ms: length };
        if !song.title.is_empty() && !found.wanted.contains(&song) { found.wanted.push(song) }
    }
    Some(content["totalCount"].as_u64()? as usize)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cookies_and_pages_are_understood() {
        assert_eq!(sapisid("a=b; __Secure-3PAPISID=x/y; SAPISID=z"), Some("z"));
        assert_eq!(sapisid("a=b; __Secure-3PAPISID=x/y"), Some("x/y"));
        assert_eq!(sapisid("SAPISID="), None);
        let page = r#"<tr class="chartlist-row"><td class="chartlist-name"><a href="/x">Tom &amp; Jerry</a></td><td class="chartlist-artist"><a href="/y">A</a></td></tr><tr class="chartlist-row"><td></td></tr>"#;
        assert_eq!(loved(page), [Wanted { title: "Tom & Jerry".into(), artist: "A".into(), ..Default::default() }]);
    }

    #[test]
    fn the_spotify_player_tells_what_is_there() {
        let v = json!({ "data": { "me": { "profile": { "name": "", "username": "me", "avatar": { "sources": [{ "url": "https://a" }] } }, "libraryV3": { "items": [
            { "item": { "_uri": "spotify:playlist:1", "data": { "name": "Mix", "ownerV2": { "data": { "name": "Me" } } } } },
            { "item": { "_uri": "spotify:user:x:collection", "data": { "__typename": "PseudoPlaylist", "name": "Liked Songs", "count": 7 } } },
            { "item": { "_uri": "spotify:album:9", "data": { "name": "No" } } } ] } } } });
        assert_eq!(spotify_member(&v).unwrap().name, "me");
        let offers = spotify_offers(&v).unwrap();
        assert_eq!(offers.iter().map(|o| (o.id.as_str(), o.detail.as_str())).collect::<Vec<_>>(), [("liked", "7"), ("1", "Me")]);
        let page = json!({ "data": { "playlistV2": { "name": "Mix", "content": { "totalCount": 2, "items": [
            { "itemV2": { "data": { "name": "Yellow", "artists": { "items": [{ "profile": { "name": "Coldplay" } }] }, "trackDuration": { "totalMilliseconds": 5 } } } } ] } } } });
        let mut found = Found::default();
        assert_eq!((spotify_songs(&page, &mut found), spotify_songs(&page, &mut found)), (Some(2), Some(2)));
        assert_eq!((found.name.as_str(), found.wanted.len(), found.wanted[0].artist.as_str()), ("Mix", 1, "Coldplay"));
    }
}
