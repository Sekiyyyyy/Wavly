//! Serialize dependent writes. Keep just the affected page Arcs for rollback.
use super::*;
use wavly_core::library::Position;
pub enum Change {
    Like(Track, bool),
    Save(LibraryItem, bool),
    Pin(String, bool),
    Create(String),
    Edit(String, String, String),
    Delete(String),
    Add(String, Track),
    Remove(String, String),
    Move(String, String, Position),
}
use Change::*;
pub struct Undo {
    pages: Pages,
    keys: Vec<Route>,
    delete: Option<String>,
    message: &'static str,
    membership: Option<(String, bool)>,
    liked: Option<(String, bool)>,
}
impl Change {
    fn message(&self) -> &'static str {
        match self {
            Like(_, true) => tr("Added to Liked Songs"),
            Like(_, false) => tr("Removed from Liked Songs"),
            Save(i, true) if i.kind == LibraryKind::Artist => tr("Following"),
            Save(i, false) if i.kind == LibraryKind::Artist => tr("Unfollowed"),
            Save(_, true) => tr("Saved to Your Library"),
            Save(_, false) => tr("Removed from Your Library"),
            Pin(_, true) => tr("Pinned"),
            Pin(_, false) => tr("Unpinned"),
            Create(_) => tr("Playlist created"),
            Edit(..) => tr("Changes saved"),
            Delete(_) => tr("Removed from library"),
            Add(..) => tr("Added to playlist"),
            Remove(..) => tr("Removed from playlist"),
            Move(..) => tr("Track moved"),
        }
    }
    /// Returns the uri of a list that is new.
    fn apply(self, library: &wavly_core::library::Library) -> Result<Option<String>, CoreError> {
        match self {
            Like(t, on) => library.like(&t, on)?,
            Save(i, on) => library.save(&i, on)?,
            Pin(u, on) => library.pin(&u, on)?,
            Create(name) => return library.create(&name).map(Some),
            Edit(u, name, about) => library.rename(&u, &name, &about)?,
            Delete(u) => library.delete(&u)?,
            Add(u, t) => library.add(&u, &t)?,
            Remove(u, id) => library.remove(&u, &id)?,
            Move(u, id, to) => library.move_track(&u, &id, &to)?,
        }
        Ok(None)
    }
    fn keys(&self) -> Vec<Route> {
        match self {
            Like(..) => vec![Route::item(LIKED), Route::library()],
            Add(u, _) | Remove(u, _) | Move(u, ..) | Edit(u, ..) => vec![Route::item(u), Route::library()],
            _ => vec![Route::library()],
        }
    }
    fn preview(&self, p: &mut Page, root: bool) {
        match p {
            Page::Library(lib) => {
                let items = &mut lib.items;
                match self {
                    Save(i, true) if root => items.insert(0, LibraryItem { added_at: session::iso(session::now_ms()), ..i.clone() }),
                    Save(i, false) => items.retain(|x| x.uri != i.uri),
                    Delete(u) => items.retain(|x| x.uri != *u),
                    Create(n) if root => items.insert(
                        0,
                        LibraryItem {
                            name: n.clone(),
                            kind: LibraryKind::Playlist,
                            subtitle: tr("Saving…").into(),
                            added_at: session::iso(session::now_ms()),
                            ..Default::default()
                        },
                    ),
                    Edit(u, n, _) => {
                        if let Some(i) = items.iter_mut().find(|x| x.uri == *u) {
                            i.name = n.clone()
                        }
                    }
                    Pin(u, val) => {
                        if let Some(i) = items.iter_mut().find(|x| x.uri == *u) {
                            i.pinned = *val
                        }
                        items.sort_by_key(|x| !x.pinned)
                    }
                    _ => (),
                }
            }
            Page::List(l) => {
                match self {
                    Like(t, true) => {
                        l.tracks.insert(0, t.clone());
                        l.uids.insert(0, String::new())
                    }
                    Like(t, false) => {
                        if let Some(i) = l.tracks.iter().position(|x| x.uri == t.uri) {
                            l.tracks.remove(i);
                            if i < l.uids.len() {
                                l.uids.remove(i);
                            }
                        }
                    }
                    Edit(_, n, d) => {
                        l.title = n.clone();
                        l.description = d.clone()
                    }
                    Add(_, t) => {
                        l.tracks.push(t.clone());
                        l.uids.push(String::new())
                    }
                    Remove(_, id) | Move(_, id, _)
                        if !id.is_empty() && l.uids.len() == l.tracks.len() =>
                    {
                        if let Some(i) = l.uids.iter().position(|x| x == id) {
                            let t = l.tracks.remove(i);
                            let uid = l.uids.remove(i);
                            if let Move(_, _, pos) = self {
                                let dest = match pos {
                                    Position::Top => 0,
                                    Position::Bottom => l.uids.len(),
                                    Position::Before(k) => {
                                        l.uids.iter().position(|x| x == k).unwrap_or(i)
                                    }
                                    Position::After(k) => {
                                        l.uids.iter().position(|x| x == k).map_or(i, |j| j + 1)
                                    }
                                };
                                l.tracks.insert(dest, t);
                                l.uids.insert(dest, uid)
                            }
                        }
                    }
                    _ => (),
                }
                l.total_tracks = l.tracks.len() as u64;
                l.total_ms = l.tracks.iter().map(|t| t.duration_ms).sum()
            }
            _ => (),
        }
    }
}
impl Desk {
    pub fn change(&mut self, ctx: &mut Context, c: Change) {
        if self.pending.is_some() {
            ctx.toast(Some(Icon::Clock), tr("Wait for the current edit to finish"));
            return;
        }
        let mut keys = c.keys();
        if !matches!(c, Like(..) | Add(..) | Remove(..) | Move(..)) {
            keys.extend(
                self.pages
                    .keys()
                    .filter(|r| matches!(r,Route::Library(u) if !u.is_empty()))
                    .cloned(),
            );
        }
        let mut old = Pages::new();
        for r in &keys {
            self.loading.remove(r);
            if let Some(p) = self.pages.get_mut(r) {
                old.insert(r.clone(), p.clone());
                c.preview(Arc::make_mut(p), r == &Route::library())
            }
        }
        let liked = if let Like(t, _) = &c {
            Some((t.uri.clone(), self.likes.contains(&t.uri)))
        } else {
            None
        };
        if let Like(t, val) = &c {
            if *val {
                self.likes.insert(t.uri.clone());
            } else {
                self.likes.remove(&t.uri);
            }
        }
        self.v.revision += 1;
        let membership = if let Save(i, value) = &c {
            Some((
                i.uri.clone(),
                self.v
                    .membership
                    .insert(i.uri.clone(), *value)
                    .unwrap_or(!value),
            ))
        } else {
            None
        };
        self.pending = Some(Undo {
            pages: old,
            keys,
            delete: if let Delete(u) = &c {
                Some(u.clone())
            } else {
                None
            },
            message: c.message(),
            membership,
            liked,
        });
        let j = self.jobs.clone();
        tokio::task::spawn_blocking(move || j.send(Event::Changed(c.apply(&j.api.library).map_err(|_| tr("Couldn’t save changes. Check the free space on your drive.")))));
    }
    pub fn finish_change(&mut self, ctx: &mut Context, res: Result<Option<String>, &'static str>) {
        let Some(undo) = self.pending.take() else {
            return;
        };
        let mut add_after: Option<(String, Track)> = None;
        match res {
            Err(msg) => {
                self.v.create_add_track = None;
                if let Some((u, value)) = undo.membership {
                    self.v.membership.insert(u, value);
                }
                if let Some((u, was)) = undo.liked {
                    if was {
                        self.likes.insert(u);
                    } else {
                        self.likes.remove(&u);
                    }
                }
                self.pages.extend(undo.pages);
                if let Some(Page::List(l)) = self.pages.get(&Route::item(LIKED)).map(AsRef::as_ref)
                {
                    self.likes = l.tracks.iter().map(|t| t.uri.clone()).collect()
                }
                ctx.toast(Some(Icon::Warning), msg)
            }
            Ok(new) => {
                ctx.toast(Some(Icon::Check), undo.message);
                if let Some(u) = undo.delete {
                    self.pages.remove(&Route::item(&u));
                    self.pages.remove(&Route::Library(u.clone()));
                    if self.route.uri() == u {
                        self.go(Route::library())
                    }
                }
                if let Some(u) = new {
                    if let Some(track) = self.v.create_add_track.take() {
                        add_after = Some((u, track));
                    } else {
                        self.go(Route::item(&u))
                    }
                }
            }
        }
        for k in undo.keys {
            if k == Route::library() || self.pages.contains_key(&k) {
                self.reload(k)
            }
        }
        if let Some((u, track)) = add_after {
            self.change(ctx, Change::Add(u, track));
        }
    }
    pub fn like(&mut self, ctx: &mut Context, t: &Track) {
        if t.uri.starts_with("wavly:track:") {
            if !self.pages.contains_key(&Route::item(LIKED)) {
                self.reload(Route::item(LIKED));
                ctx.toast(Some(Icon::Clock), tr("Refreshing Liked Songs"));
                return;
            }
            self.change(ctx, Like(t.clone(), !self.saved(&t.uri)))
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn moving_duplicates_uses_row_ids() {
        let t = Track {
            uri: "same".into(),
            ..Default::default()
        };
        let mut p = Page::List(PlaylistPage {
            tracks: vec![t.clone(), t.clone(), t],
            uids: vec!["a".into(), "b".into(), "c".into()],
            ..Default::default()
        });
        Move("p".into(), "a".into(), Position::After("b".into())).preview(&mut p, false);
        Remove("p".into(), "c".into()).preview(&mut p, false);
        let Page::List(l) = p else { panic!() };
        assert_eq!(l.uids, ["b", "a"]);
        assert_eq!(l.total_tracks, 2);
    }
}
