//! The page of Listen Together: starting a party or joining one, and then who is in it and what
//! its host decides. How devices stay in time is in `wavly-core/src/party.rs`.
use super::*;
use accounts::small_button;
use wavly_core::party::{self, Party, Preview, Trouble};

#[derive(Default)]
pub struct State {
    code: String,
    busy: bool,
    trouble: Option<String>,
    /// The invite that was looked up last, and what was found.
    looked: Option<(String, Option<Result<Preview, Trouble>>)>,
}
pub enum News {
    Entered(Result<String, Trouble>),
    Looked(String, Result<Preview, Trouble>),
}

fn say(t: &Trouble) -> String {
    match t {
        Trouble::NoServer => tr("There is no party server yet. Enter the address of one below."),
        Trouble::Offline => tr("The party server can’t be reached."),
        Trouble::Gone => tr("This party is over, or its code is wrong."),
        Trouble::Full => tr("This party is full."),
        Trouble::Kicked => tr("The host removed you from the party."),
        Trouble::Refused(why) => tr(why),
    }
    .to_owned()
}
fn field(ui: &mut Ui, key: &str, a: Rect, value: &mut String, label: &str, hint: &str) -> Response {
    let r = ui.in_rect(key, a, |ui| ui.add(TextEdit::new(value).hint(hint).width(a.width())));
    ui.ctx.access_label(r.id, label);
    r
}

impl Desk {
    /// The server parties are made on: that of the listener, or Wavly's.
    fn party_server(&self) -> String {
        let own = self.extra.party_server.trim();
        if own.is_empty() { party::SERVER.into() } else { own.into() }
    }
    /// Starts a party, or joins that of an invite.
    pub fn enter_party(&mut self, invite: Option<(String, Option<String>)>) {
        let session = self.jobs.api.account.session();
        let own = self.extra.party_name.trim();
        let name = if own.is_empty() { session.as_ref().map(|s| s.name.clone()).unwrap_or_default() } else { own.into() };
        let st = &mut self.v.party;
        if name.is_empty() {
            st.trouble = Some(tr("Enter the name others should see first.").into());
            return;
        }
        (st.busy, st.trouble) = (true, None);
        let picture = session.and_then(|s| s.avatar).filter(|u| u.starts_with("https://"));
        let server = invite.as_ref().and_then(|i| i.1.clone()).unwrap_or_else(|| self.party_server());
        let (jobs, player, autoplay) = (self.jobs.clone(), self.player.clone(), self.audio.auto_advance);
        tokio::spawn(async move {
            let party = player.party();
            let done = match invite {
                Some((code, _)) => party.join(&server, &code, &name, picture.as_deref()).await,
                None => party.create(&server, &name, picture.as_deref(), autoplay).await,
            };
            if done.is_ok() {
                player.follow_party(jobs.api.clone())
            }
            jobs.send(Event::Party(News::Entered(done)))
        });
    }
    pub fn party_news(&mut self, ctx: &mut Context, news: News) {
        ctx.request_repaint();
        let st = &mut self.v.party;
        match news {
            News::Entered(done) => {
                st.busy = false;
                match done {
                    Ok(_) => st.code.clear(),
                    Err(why) => st.trouble = Some(say(&why)),
                }
            }
            News::Looked(invite, found) => {
                if st.looked.as_ref().is_some_and(|l| l.0 == invite) {
                    st.looked = Some((invite, Some(found)))
                }
            }
        }
    }
    /// What the party has to say while its page may not be open.
    pub fn party_tick(&mut self, ctx: &mut Context) {
        if let Some(why) = self.player.party().news() {
            ctx.toast(Some(Icon::Info), say(&why))
        }
    }
    /// One line in the settings: which party this is, or what it is for.
    pub fn party_line(&self) -> String {
        self.player.party().with(|s| match &s.code {
            Some(code) => tf("In party {code}", &[("code", code)]),
            None => tr("Listen in sync with friends").into(),
        })
    }

    pub fn party_page(&mut self, ui: &mut Ui, invite: &str) {
        page_title(ui, "Listen Together");
        let state = self.player.party().state();
        match party::parse_invite(invite) {
            _ if state.code.is_some() => self.in_party(ui, &state),
            Some(found) => self.invited(ui, invite, found),
            None => self.start_or_join(ui),
        }
        if let Some(why) = self.v.party.trouble.as_ref().filter(|_| state.code.is_none()) {
            let a = row(ui, 30.);
            text(ui, sub(a, 2., 6., a.width(), 22.), why, 13., Weight::Medium, accent_color())
        }
    }
    fn start_or_join(&mut self, ui: &mut Ui) {
        para(ui, tr("Listen to the same music at the same moment, on up to five devices. Everybody in the party can play, pause and skip."));
        ui.space(6.);
        let busy = self.v.party.busy;
        let a = self.line(ui, 62.);
        let right = vec2(a.right() - 14., a.center().y);
        let (start, w) = small_button(ui, "start", right, if busy { tr("One moment…") } else { tr("Start") }, true);
        text(ui, sub(a, 16., 12., a.width() - w - 44., 20.), tr("Start a party"), 13.5, Weight::Medium, text_color());
        text(ui, sub(a, 16., 32., a.width() - w - 44., 18.), tr("What you are playing comes along."), 12., Weight::Regular, muted_color());
        if start && !busy {
            self.enter_party(None)
        }
        let a = self.line(ui, 54.);
        let (join, w) = small_button(ui, "join", vec2(a.right() - 14., a.center().y), tr("Join"), false);
        text(ui, sub(a, 16., 0., a.width() - w - 180., 54.), tr("Join with a code"), 13.5, Weight::Medium, text_color());
        let r = field(ui, "code", sub(a, a.width() - w - 144., 9., 120., 36.), &mut self.v.party.code, tr("Code of the party"), "ABC123");
        self.v.editing |= r.focused;
        if join || r.focused && ui.ctx.input.key(Key::Enter) {
            // A whole invite may be pasted there too.
            let typed = self.v.party.code.clone();
            match party::parse_invite(&typed).or_else(|| party::clean_code(&typed).map(|c| (c, None))) {
                Some(found) if !busy => self.enter_party(Some(found)),
                Some(_) => (),
                None => self.v.party.trouble = Some(tr("A code has six letters or digits.").into()),
            }
        }
        ui.space(14.);
        section_title(ui, tr("You"));
        let name = self.jobs.api.account.session().map(|s| s.name).unwrap_or_else(|| tr("Your name").into());
        let b = self.setting(ui, tr("Name in parties"));
        let r = field(ui, "party-name", b, &mut self.extra.party_name, tr("Name in parties"), &name);
        let b = self.setting(ui, tr("Party server"));
        let hint = if party::SERVER.is_empty() { "party.example.com" } else { party::SERVER.trim_start_matches("https://") };
        let s = field(ui, "party-server", b, &mut self.extra.party_server, tr("Party server"), hint);
        self.v.editing |= r.focused || s.focused;
        if r.changed || s.changed {
            self.save()
        }
        para(ui, if party::SERVER.is_empty() {
            tr("Wavly runs no party server of its own yet. The one in the backend folder of its source code can run on any computer the others can reach.")
        } else {
            tr("Leave the server empty to use that of Wavly. Whoever joins you uses the server your party is on.")
        })
    }
    fn invited(&mut self, ui: &mut Ui, invite: &str, found: (String, Option<String>)) {
        if self.v.party.looked.as_ref().is_none_or(|l| l.0 != invite) {
            self.v.party.looked = Some((invite.into(), None));
            let (jobs, invite, code) = (self.jobs.clone(), invite.to_owned(), found.0.clone());
            let server = found.1.clone().unwrap_or_else(|| self.party_server());
            tokio::spawn(async move { jobs.send(Event::Party(News::Looked(invite, Party::preview(&server, &code).await))) });
        }
        let looked = self.v.party.looked.as_ref().and_then(|l| l.1.clone());
        let (line, open) = match &looked {
            None => (tr("Looking for the party…").to_owned(), false),
            Some(Err(why)) => (say(why), false),
            Some(Ok(p)) => {
                let count = [("count", &*p.member_count.to_string()), ("most", &*p.max_members.to_string())];
                let whose = tf("The party of {name}", &[("name", &p.host_name)]);
                (format!("{whose} · {}", tf("{count} of {most} listening", &count)), !p.is_full)
            }
        };
        let full = matches!(&looked, Some(Ok(p)) if p.is_full);
        let busy = self.v.party.busy;
        let label = if full { tr("This party is full.") } else if busy { tr("One moment…") } else { tr("Join") };
        if self.code_card(ui, &found.0, &line, Icon::Plus, label) && open && !busy {
            self.enter_party(Some(found))
        }
    }
    /// The code in large letters, as the phone shows it, with a line and a button below.
    fn code_card(&mut self, ui: &mut Ui, code: &str, line: &str, i: Icon, label: &str) -> bool {
        let a = self.line(ui, 172.);
        // Spaced out, so it can be read aloud.
        let wide: String = code.chars().flat_map(|c| [c, '\u{2009}', '\u{2009}']).collect();
        center(ui, sub(a, 0., 24., a.width(), 50.), wide.trim_end(), 40., Weight::Bold, text_color());
        center(ui, sub(a, 16., 78., a.width() - 32., 22.), line, 13., Weight::Regular, muted_color());
        let w = ui.ctx.measure(label, 13., Weight::Semibold).x + 58.;
        pill(ui, "code-action", Rect::from_center_size(vec2(a.center().x, a.top() + 132.), vec2(w, 38.)), label, Some(i), true)
    }
    fn in_party(&mut self, ui: &mut Ui, s: &party::State) {
        let party = self.player.party().clone();
        let status = match s.round_trip() {
            _ if !s.live => tr("Connecting again…").to_owned(),
            Some(ms) => tf("In step · {ms} ms to the server", &[("ms", &ms.to_string())]),
            None => tr("Measuring the clock…").into(),
        };
        if self.code_card(ui, s.code.as_deref().unwrap_or_default(), &status, Icon::Copy, tr("Copy invite link")) {
            ui.ctx.copy_text(s.invite());
            ui.ctx.toast(Some(Icon::Link), tr("Invite copied"))
        }
        ui.space(14.);
        let count = [("count", &*s.members.len().to_string()), ("most", &*s.max_members.to_string())];
        section_title(ui, &tf("{count} of {most} listening", &count));
        for m in &s.members {
            let me = m.member_id == s.you.member_id;
            let a = self.line(ui, 54.);
            self.person(ui, sub(a, 14., 10., 34., 34.), &m.display_name, m.avatar_url.as_deref().unwrap_or_default());
            let mut end = a.width() - 16.;
            if s.you.is_host && !me {
                end -= 32.;
                if frame::ghost(ui, ("kick", &m.member_id), sub(a, end, 11., 32., 32.), Icon::Close, 16., tr("Remove from the party"), false) {
                    party.kick(&m.member_id)
                }
                end -= 8.
            }
            let role = [if m.is_host { tr("Host") } else { "" }, if m.connected { "" } else { tr("Connecting again…") }];
            let role = role.into_iter().filter(|r| !r.is_empty()).collect::<Vec<_>>().join(" · ");
            let w = ui.ctx.measure(&role, 12.5, Weight::Regular).x + 1.;
            text(ui, sub(a, end - w, 0., w, 54.), &role, 12.5, Weight::Regular, muted_color());
            let name = if me { tf("{name} (you)", &[("name", &m.display_name)]) } else { m.display_name.clone() };
            text(ui, sub(a, 60., 0., end - w - 72., 54.), &name, 13.5, Weight::Medium, text_color())
        }
        ui.space(14.);
        section_title(ui, tr("Party"));
        if self.setting_switch(ui, tr("Similar songs when the queue runs out"), s.playback.autoplay_enabled) && !s.locked() {
            party.set_autoplay(!s.playback.autoplay_enabled)
        }
        if s.you.is_host && self.setting_switch(ui, tr("Only I control the music"), s.host_only) {
            party.set_host_only(!s.host_only)
        }
        if s.locked() {
            para(ui, tr("The host controls the music in this party. You can still pause on this device."))
        }
        if !s.activity.is_empty() {
            ui.space(14.);
            section_title(ui, tr("Activity"));
            for what in &s.activity {
                let a = row(ui, 24.);
                let line = format!("{} · {}", what.by, if what.detail.is_empty() { &what.action } else { &what.detail });
                text(ui, sub(a, 2., 0., a.width() - 4., 24.), &line, 13., Weight::Regular, muted_color())
            }
        }
        ui.space(16.);
        if action(ui, tr("Leave the party"), Icon::LogOut, false) {
            tokio::spawn(async move { party.leave().await });
        }
        ui.space(20.)
    }
}
