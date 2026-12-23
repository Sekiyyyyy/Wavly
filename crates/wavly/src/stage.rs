//! What the full screen player shows next to the cover, skipping, and the audio outputs.
use super::*;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Mode {
    Cover,
    #[default]
    Lyrics,
    Queue,
}
#[derive(Default)]
pub struct Stage {
    pub mode: Mode,
}
pub(crate) fn phase(time: f64, start: f64, duration: f64) -> f32 {
    let x = ((time - start) / duration).clamp(0., 1.) as f32;
    1. - (1. - x).powi(3) * (1. + 3. * x)
}
impl Desk {
    pub fn skip(&mut self, step: i8) {
        if step < 0 {
            self.player.previous()
        } else {
            self.player.next()
        }
    }
    /// What stands next to the cover. A video opens on its own, and the words come with a press.
    pub fn stage_mode(&self) -> Mode {
        if self.v.screen.shows_video() && !self.v.screen.picked { Mode::Cover } else { self.v.stage.mode }
    }
    /// Shows the lyrics next to the big cover, or takes them away.
    pub fn show_words(&mut self) {
        self.v.stage.mode = if self.stage_mode() == Mode::Lyrics { Mode::Cover } else { Mode::Lyrics };
        self.v.screen.picked = true
    }
    pub fn devices(&mut self, ui: &mut Ui) {
        let a = row(ui, 54.);
        surface(ui, a, 16., 0.);
        ui.painter().icon(
            vec2(a.left() + 25., a.center().y),
            23.,
            Icon::Devices,
            accent_color(),
        );
        text(
            ui,
            sub(a, 47., 0., a.width() - 96., 54.),
            tr("This computer"),
            16.,
            Weight::Bold,
            text_color(),
        );
        if icon(
            ui,
            "refresh-outputs",
            sub(a, a.width() - 45., 8., 38., 38.),
            Icon::Repeat,
            tr("Refresh outputs"),
            false,
        ) {
            self.v.outputs = None;
            self.jobs.outputs()
        }
        let Some(devices) = &self.v.outputs else {
            spinner(ui, ui.available().center(), 1.);
            return;
        };
        if self
            .extra
            .output
            .as_ref()
            .is_some_and(|id| !devices.iter().any(|(d, _)| d == id))
        {
            para(ui, tr("Output unavailable. Choose a connected device."))
        }
        let mut change = None;
        ScrollArea::new()
            .id("outputs")
            .fade(6., 20.)
            .show(ui, |ui| {
                for (id, name) in std::iter::once((None, tr("System default")))
                    .chain(devices.iter().map(|(d, name)| (Some(d), name.as_str())))
                {
                    let b = row(ui, 54.);
                    let on = self.extra.output.as_ref() == id;
                    let (r, h) = hit(ui, id, b, name);
                    ui.painter()
                        .fill(b, 14., Color::white(if on { 0.12 } else { 0.07 * h }));
                    text(
                        ui,
                        sub(b, 11., 0., b.width() - 50., 54.),
                        name,
                        14.,
                        Weight::Semibold,
                        if on { accent_color() } else { text_color() },
                    );
                    if on {
                        ui.painter().icon(
                            vec2(b.right() - 21., b.center().y),
                            20.,
                            Icon::Check,
                            accent_color(),
                        )
                    }
                    if r.hovered {
                        tooltip(ui.ctx, r.id, b, name)
                    }
                    if r.clicked() && !on {
                        change = Some(id.cloned());
                    }
                }
            });
        if let Some(output) = change {
            self.extra.switch_eq_output(output);
            self.v.eq = Default::default();
            self.player.equalizer().configure(self.extra.eq_config());
            self.player
                .send(PlayerCommand::SetOutput(self.extra.output.clone()));
            self.save();
        }
    }
}
