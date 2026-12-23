//! Whether a song of one catalogue is the same recording as a song of another. The rules and their
//! weights are those of `TrackMatcher.kt` and `trackMatcher.ts`, without their part for kana.
//!
//! A title is taken apart into the words that carry identity (must agree), the marks of another
//! take such as remix or live (must agree both ways), and packaging (breaks a tie, never a veto).

use crate::catalog::Track;
use icu_normalizer::{ComposingNormalizerBorrowed, DecomposingNormalizerBorrowed};
use std::collections::BTreeSet;

/// A song as another service describes it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Wanted {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub duration_ms: u64,
}

const VERSIONS: &[&str] = &[
    "remix", "remixes", "rmx", "refix", "flip", "bootleg", "mashup", "medley", "live", "concert", "unplugged", "acoustic", "instrumental", "karaoke",
    "vocals", "vocal", "acapella", "acappella", "backing", "stems", "stem", "cover", "demo", "reprise", "remake", "rework", "extended", "edit",
    "version", "mix", "dub", "vip", "session", "sessions", "sped", "slowed", "reverb", "nightcore", "lofi", "orchestral", "symphonic", "part", "pt",
    "chapter", "カバー", "カラオケ", "リミックス", "ライブ", "アコースティック", "インスト", "バージョン", "翻唱", "现场", "混音", "커버", "라이브", "리믹스",
];
const TRAILING_TAKES: &[&str] = &["instrumental", "karaoke", "acapella", "acappella", "remix", "rmx", "nightcore"];
const NEUTRAL: &[&str] = &[
    "albumversion", "originalversion", "originalmix", "singleversion", "radioversion", "radioedit", "stereoversion", "monoversion", "studioversion",
    "fullversion", "standardversion", "explicitversion", "deluxeversion", "originaltrack",
];
const NOISE: &[&str] = &[
    "official", "video", "audio", "lyrics", "lyric", "lyrical", "visualizer", "song", "songs", "full", "music", "the", "and", "from", "feat", "ft",
    "featuring", "with", "new", "latest", "free", "download", "remaster", "remastered", "explicit", "clean", "bonus", "track", "deluxe", "original",
    "album", "single", "hd", "hq", "4k", "mp3",
];
const TRAILING_NOISE: &[&str] = &["song", "songs", "video", "audio", "lyrics", "lyric", "lyrical", "official", "full", "hd", "hq", "4k", "mp3", "ost", "soundtrack"];
const ALBUM_NOISE: &[&str] = &["album", "deluxe", "edition", "expanded", "remaster", "remastered", "version", "explicit", "clean", "bonus", "anniversary"];

const DURATION_LIMIT: u64 = 30;
const VIDEO_LIMIT: u64 = 90;

fn normalize(text: &str) -> String {
    let text = ComposingNormalizerBorrowed::new_nfkc().normalize(text).to_lowercase();
    text.replace('&', " and ").replace(['「', '『', '【', '〈', '《', '〔', '['], "(").replace(['」', '』', '】', '〉', '》', '〕', ']'], ")")
}
/// Latin letters without their accents. Other scripts keep their marks.
pub(crate) fn fold(text: &str) -> String {
    let latin = |c: char| matches!(c, 'ı' | '\u{c0}'..='\u{24f}' | '\u{1e00}'..='\u{1eff}');
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            'ı' => out.push('i'),
            c if latin(c) => out.extend(DecomposingNormalizerBorrowed::new_nfd().normalize(c.encode_utf8(&mut [0; 4])).chars().filter(|c| !('\u{300}'..='\u{36f}').contains(c))),
            c => out.push(c),
        }
    }
    out
}
fn words(text: &str) -> Vec<String> {
    let split = text.split(|c: char| c.is_whitespace() || matches!(c, '.' | '·' | '~' | '〜'));
    split.map(|w| w.chars().filter(|c| c.is_alphanumeric()).collect::<String>()).filter(|w| !w.is_empty()).collect()
}
fn far_east(c: char) -> bool {
    matches!(c, '\u{3040}'..='\u{30ff}' | '\u{4e00}'..='\u{9fff}' | '\u{ac00}'..='\u{d7af}')
}

#[derive(Debug, Default)]
struct Title {
    core: String,
    versions: BTreeSet<String>,
    context: BTreeSet<String>,
}
impl Title {
    /// Puts what stands beside the title where it belongs.
    fn aside(&mut self, text: &str) {
        let words = words(text);
        if NEUTRAL.contains(&words.concat().as_str()) {
            return;
        }
        let marks: Vec<_> = words.iter().filter(|w| VERSIONS.contains(&w.as_str())).cloned().collect();
        if marks.is_empty() {
            self.context.extend(words.into_iter().filter(|w| (w.chars().count() > 2 || w.chars().any(far_east)) && !NOISE.contains(&w.as_str())))
        } else {
            self.versions.extend(marks)
        }
    }

    fn of(raw: &str, artist: &str) -> Self {
        let mut t = Self::default();
        let mut text = normalize(raw);
        // Brackets, from the inside out. One that is never closed goes on to the end.
        while let Some(open) = text.rfind('(') {
            let close = text[open..].find(')').map(|i| open + i);
            t.aside(&text[open + 1..close.unwrap_or(text.len())]);
            text.replace_range(open..close.map_or(text.len(), |c| c + 1), " ")
        }
        let credited: Vec<String> = words(&normalize(artist));
        let is_artist = |s: &str| { let w = words(s); !w.is_empty() && w.iter().all(|w| credited.contains(w)) };
        for _ in 0..3 {
            let Some((head, tail)) = dash(&text) else { break };
            // "Artist - Title" is as common as "Title - Remix".
            let (keep, side) = if is_artist(head) { (tail, head) } else { (head, tail) };
            t.aside(side);
            text = keep.to_owned()
        }
        // Everything after a credit, unless the title begins with such a word.
        let starts = text.split_whitespace().scan(0, |at, w| { *at = text[*at..].find(w).map_or(*at, |i| *at + i) + w.len(); Some((*at - w.len(), w)) });
        let cut = starts.skip(1).find(|(_, w)| matches!(w.trim_end_matches('.'), "feat" | "ft" | "featuring" | "with")).map(|s| s.0);
        if let Some(cut) = cut { text.truncate(cut) }

        let mut list = words(&text);
        list.retain(|w| w != "and");
        while list.len() > 1 {
            let last = list.last().unwrap().clone();
            if TRAILING_TAKES.contains(&last.as_str()) {
                t.versions.insert(last);
            } else if !TRAILING_NOISE.contains(&last.as_str()) {
                break;
            }
            list.pop();
        }
        t.core = fold(&list.concat());
        t
    }
}
/// The text before and after a dash or bar that stands alone.
fn dash(text: &str) -> Option<(&str, &str)> {
    let mark = |c: char| matches!(c, '-' | '–' | '—' | '|');
    let alone = |i: usize, c: char| {
        let (before, after) = (&text[..i], text[i + c.len_utf8()..].trim_start_matches(mark));
        before.ends_with(char::is_whitespace) && after.starts_with(char::is_whitespace) && !before.trim().is_empty() && !after.trim().is_empty()
    };
    let (i, _) = text.char_indices().find(|&(i, c)| mark(c) && alone(i, c))?;
    Some((text[..i].trim(), text[i..].trim_start_matches(mark).trim()))
}

/// The credited artists, each as its words.
fn artists(credit: &str) -> BTreeSet<Vec<String>> {
    let text = fold(&normalize(credit)).replace([',', '/', ';', '·', '|', '、', '，', '×'], " and ");
    let between = |w: &&str| matches!(w.trim_end_matches('.'), "and" | "x" | "vs" | "feat" | "ft" | "featuring" | "with");
    let parts: Vec<&str> = text.split_whitespace().collect();
    parts.split(|w| between(w)).map(|name| words(&name.join(" ")).into_iter().filter(|w| w.chars().count() > 1).collect::<Vec<_>>()).filter(|n| !n.is_empty()).collect()
}
fn shares_artist(a: &BTreeSet<Vec<String>>, b: &BTreeSet<Vec<String>>) -> bool {
    let within = |outer: &[String], inner: &[String]| outer.windows(inner.len()).any(|w| w == inner);
    a.iter().any(|a| b.iter().any(|b| within(a, b) || within(b, a)))
}
fn album_key(name: &str) -> String {
    let mut text = normalize(name);
    while let Some(open) = text.rfind('(') {
        let end = text[open..].find(')').map_or(text.len(), |i| open + i + 1);
        text.replace_range(open..end, " ")
    }
    words(&text).into_iter().filter(|w| !ALBUM_NOISE.contains(&w.as_str())).collect()
}

/// How sure it is that `t` is the recording, and whether an artist agrees. `None` when it is another.
fn score(t: &Track, want: &Wanted) -> Option<(i32, bool)> {
    let (a, b) = (Title::of(&want.title, &want.artist), Title::of(&t.title, &t.artist_names));
    if a.core.is_empty() || b.core.is_empty() || a.versions != b.versions {
        return None;
    }
    let long = a.core.chars().count() > 3 && b.core.chars().count() > 3;
    if a.core != b.core && !(long && (a.core.contains(&b.core) || b.core.contains(&a.core))) {
        return None;
    }
    let drift = (want.duration_ms > 0 && t.duration_ms > 0).then(|| (want.duration_ms / 1000).abs_diff(t.duration_ms / 1000));
    let (wanted, got) = (artists(&want.artist), artists(&t.artist_names));
    let (credit, credited) = if wanted.is_empty() || got.is_empty() {
        (0, true)
    } else if shares_artist(&wanted, &got) {
        (if wanted == got { 25 } else { 10 }, true)
    } else if drift.is_some_and(|d| d <= 2) {
        // A composer here, a singer there: the same length to the second vouches for it.
        (-30, false)
    } else {
        return None;
    };
    let length = match drift {
        None => 0,
        Some(d) if d <= 3 => 40,
        Some(d) if d <= DURATION_LIMIT => 15,
        // A music video has an intro.
        Some(d) if d <= VIDEO_LIMIT && credited => 0,
        Some(_) => return None,
    };
    let (x, y) = (album_key(&want.album), t.album.as_ref().map(|a| album_key(&a.name)).unwrap_or_default());
    let album = if !x.is_empty() && x == y { 35 } else { 0 };
    let context = if a.context.is_disjoint(&b.context) { 0 } else { 20 };
    Some((100 + credit + length + album + context, credited))
}

/// The answer that is this very recording, no more than `drift` seconds longer or shorter.
pub fn exact(answers: Vec<Track>, want: &Wanted, drift: u64) -> Option<Track> {
    let off = |t: &Track| (want.duration_ms / 1000).abs_diff(t.duration_ms / 1000);
    let fits = |t: &Track| score(t, want).is_some_and(|s| s.1) && (want.duration_ms == 0 || t.duration_ms == 0 || off(t) <= drift);
    answers.into_iter().filter(fits).min_by_key(off)
}

/// The recording among the answers of a search. Without a sure one it is the first by the same
/// artist: a live take is closer than nothing, a stranger's song is not.
pub fn best(answers: Vec<Track>, want: &Wanted) -> Option<Track> {
    let scored: Vec<_> = answers.iter().enumerate().filter_map(|(i, t)| score(t, want).map(|(s, credited)| (credited, s, std::cmp::Reverse(i)))).collect();
    let artist = artists(&want.artist);
    let pick = scored.into_iter().max().map(|s| s.2 .0).or_else(|| answers.iter().position(|t| artist.is_empty() || shares_artist(&artist, &artists(&t.artist_names))));
    pick.and_then(|i| answers.into_iter().nth(i))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::AlbumRef;

    fn song(title: &str, artist: &str, secs: u64) -> Track {
        Track { title: title.into(), artist_names: artist.into(), duration_ms: secs * 1000, ..Default::default() }
    }
    fn same(t: Track, title: &str, artist: &str, secs: u64) -> bool {
        score(&t, &Wanted { title: title.into(), artist: artist.into(), duration_ms: secs * 1000, ..Default::default() }).is_some()
    }

    // The cases of trackMatcher.test.ts.
    #[test]
    fn one_recording_under_different_titles() {
        assert!(same(song("Bohemian Rhapsody (Remastered 2011)", "Queen", 0), "Bohemian Rhapsody", "Queen", 0));
        assert!(same(song("Sunflower", "Post Malone, Swae Lee", 0), "Sunflower (feat. Swae Lee)", "Post Malone", 0));
        assert!(same(song("Don't Stop Me Now", "QUEEN", 0), "Dont Stop Me Now", "Queen", 0));
        assert!(same(song("좋은 날", "IU", 0), "좋은날", "IU", 0));
        assert!(same(song("Paniyon Sa", "Atif Aslam, Tulsi Kumar", 247), "Paniyon Sa (From \"Satyameva Jayate\")", "Atif Aslam", 247));
        assert!(same(song("Tum Hi Ho", "Arijit Singh", 0), "Tum Hi Ho Full Song", "Arijit Singh", 0));
        assert!(same(song("Kesariya", "Arijit Singh", 0), "Kesariya - Brahmastra | Official Video", "Arijit Singh", 0));
        assert!(same(song("Believer", "Imagine Dragons", 0), "Imagine Dragons - Believer", "Imagine Dragons", 0));
        assert!(same(song("Numb / Encore", "Jay-Z & Linkin Park", 0), "Numb / Encore", "Linkin Park", 0));
        assert!(same(song("Africa", "Toto", 0), "Africa (Album Version)", "Toto", 0));
        assert!(same(song("Clocks", "Coldplay", 0), "Clocks (Radio Edit)", "Coldplay", 0));
        assert!(same(song("Creep (Live)", "Radiohead", 0), "Creep [Live]", "Radiohead", 0));
        assert!(same(song("Clair de Lune", "Debussy", 0), "Clair de Lune", "", 0));
        assert!(same(song("Simarik", "Tarkan", 0), "Şımarık", "Tarkan", 0) && same(song("Nilüfer", "Muslum Gurses", 0), "Nilüfer", "Müslüm Gürses", 0));
        assert!(same(song("With You", "Mariah Carey", 0), "With You", "Mariah Carey", 0));
    }

    #[test]
    fn other_songs_takes_and_people_are_refused() {
        assert!(!same(song("愛情", "Artist", 0), "愛", "Artist", 0));
        assert!(!same(song("The Show Must Go On", "Queen", 0), "Bohemian Rhapsody", "Queen", 0));
        assert!(!same(song("Hurt", "Johnny Cash", 0), "Hurt", "Nine Inch Nails", 0));
        assert!(!same(song("No One Knows", "Queens of the Stone Age", 0), "No One Knows", "Queen", 0));
        assert!(!same(song("Shape of You (Acoustic)", "Ed Sheeran", 0), "Shape of You", "Ed Sheeran", 0));
        assert!(!same(song("Shape of You", "Ed Sheeran", 0), "Shape of You (Acoustic)", "Ed Sheeran", 0));
        assert!(!same(song("Faded", "Alan Walker", 0), "Faded (Slowed + Reverb)", "Alan Walker", 0));
        assert!(!same(song("Kesariya (Instrumental)", "Arijit Singh", 0), "Kesariya", "Arijit Singh", 0));
        assert!(!same(song("Levitating", "Dua Lipa", 3612), "Levitating", "Dua Lipa", 203));
        assert!(!same(song("दल", "X", 0), "दिल", "X", 0));
        // A composer is named here, a singer there.
        assert!(same(song("Jhak Maar Ke", "Neeraj Shridhar", 233), "Jhak Maar Ke", "Pritam", 233));
        assert!(!same(song("Jhak Maar Ke", "Leo Lz Mix", 241), "Jhak Maar Ke", "Pritam", 233));
    }

    #[test]
    fn the_closest_one_wins() {
        let want = |title: &str, artist: &str, secs: u64, album: &str| Wanted { title: title.into(), artist: artist.into(), album: album.into(), duration_ms: secs * 1000 };
        let pick = |answers: Vec<Track>, w: &Wanted| best(answers, w).map(|t| (t.artist_names, t.duration_ms / 1000));
        let right = song("Paniyon Sa", "Atif Aslam, Tulsi Kumar", 246);
        assert_eq!(pick(vec![song("Paniyon Sa", "Atif Aslam", 272), right.clone()], &want("Paniyon Sa", "Atif Aslam", 247, "")).unwrap().1, 246);
        let on = |album: &str, secs| Track { album: Some(AlbumRef { name: album.into(), ..Default::default() }), ..song("Brown Rang", "Yo Yo Honey Singh", secs) };
        assert_eq!(pick(vec![on("Chaar Ikke", 174), on("International Villager", 179)], &want("Brown Rang", "Yo Yo Honey Singh", 175, "International Villager")).unwrap().1, 179);
        // Credited beats vouched for.
        assert_eq!(pick(vec![song("Jhak Maar Ke", "Some Uploader", 233), song("Jhak Maar Ke", "Neeraj Shridhar", 233)], &want("Jhak Maar Ke", "Pritam, Neeraj Shridhar", 233, "")).unwrap().0, "Neeraj Shridhar");
        // Only a live take is there: better than nothing. A stranger's song is not.
        assert_eq!(pick(vec![song("Creep", "Someone", 0), song("Creep (Live)", "Radiohead", 0)], &want("Creep", "Radiohead", 0, "")).unwrap().0, "Radiohead");
        assert_eq!(pick(vec![song("Something Else", "Someone", 0)], &want("Creep", "Radiohead", 0, "")), None);
    }
}
