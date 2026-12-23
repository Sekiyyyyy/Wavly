//! Wavly's four looks, from `web/app/src/styles/tokens.css` and `state/theme.ts` of the web version.
use super::*;
use css::CustomTheme;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeId {
    #[default]
    Dynamic,
    Obsidian,
    Vinyl,
    Pearl,
}

/// A look, in the colors it has on screen.
pub struct Meta {
    pub id: ThemeId,
    pub name: &'static str,
    pub about: &'static str,
    /// The window, and the panels in it when they are solid.
    pub frame: Color,
    pub panel: Color,
    pub accent: Color,
    text: Color,
    muted: Color,
    faint: Color,
    /// Play buttons and what is on them.
    play: Color,
    on_play: Color,
    /// How much of the blurred cover shines through behind glass.
    wall: f32,
    /// How strongly panels are washed in the color of the cover, and that color before one plays.
    pub wash: f32,
    idle: Color,
}

pub const ALL: [Meta; 4] = [
    Meta {
        id: ThemeId::Dynamic,
        name: "Dynamic Cover",
        about: "Washed in the colors of the cover",
        frame: Color::hex(0x060608),
        panel: Color::hex(0x111115),
        accent: Color::hex(0xfa2d55),
        text: Color::hex(0xf5f5f9),
        muted: Color::hex(0xa9a9b8),
        faint: Color::hex(0x85859a),
        play: Color::hex(0xffffff),
        on_play: Color::hex(0x0b0b0f),
        wall: 1.,
        wash: 0.36,
        idle: Color::hex(0x3e6a98),
    },
    Meta {
        id: ThemeId::Obsidian,
        name: "Obsidian",
        about: "Pure black, for OLED screens",
        frame: Color::hex(0x000000),
        panel: Color::hex(0x0c0c0f),
        accent: Color::hex(0xfa2d55),
        text: Color::hex(0xf7f7fa),
        muted: Color::hex(0xa2a2b0),
        faint: Color::hex(0x7f7f92),
        play: Color::hex(0xffffff),
        on_play: Color::hex(0x09090d),
        wall: 0.,
        wash: 0.,
        idle: Color::BLACK,
    },
    Meta {
        id: ThemeId::Vinyl,
        name: "Warm Vinyl",
        about: "Espresso with soft amber",
        frame: Color::hex(0x0e0b09),
        panel: Color::hex(0x171310),
        accent: Color::hex(0xe5a96a),
        text: Color::hex(0xf5efe4),
        muted: Color::hex(0xb9ab97),
        faint: Color::hex(0x968974),
        play: Color::hex(0xe5a96a),
        on_play: Color::hex(0x17110a),
        wall: 0.35,
        wash: 0.2,
        idle: Color::hex(0xe5a96a),
    },
    Meta {
        id: ThemeId::Pearl,
        name: "Pearl Light",
        about: "Warm paper for daylight",
        frame: Color::hex(0xe7e5e0),
        panel: Color::hex(0xfaf9f6),
        accent: Color::hex(0xc82348),
        text: Color::hex(0x1c1a17),
        muted: Color::hex(0x5d5952),
        faint: Color::hex(0x78746c),
        play: Color::hex(0xbe2143),
        on_play: Color::hex(0xffdfe5),
        wall: 0.25,
        wash: 0.1,
        idle: Color::hex(0xc64862),
    },
];

impl ThemeId {
    pub fn meta(self) -> &'static Meta {
        &ALL[self as usize]
    }
}

impl Meta {
    /// Light looks are painted as dark ones with every grey turned over, see `Theme::mirror`.
    pub fn mirror(&self) -> bool {
        self.frame.luma() > 0.5
    }
    /// The color to paint with, so that `c` is what shows.
    pub fn paint(&self, c: Color) -> Color {
        if self.mirror() { Color::rgba(1. - c.r, 1. - c.g, 1. - c.b, c.a) } else { c }
    }
    pub fn wash_idle(&self) -> Color {
        self.idle
    }
    pub fn base(&self, solid: bool) -> CustomTheme {
        let ink = |c| Some(self.paint(c));
        CustomTheme {
            // Between solid panels is the bare window. Glass needs something behind it.
            bg_top: ink(if solid { self.frame } else { self.panel }),
            bg_bottom: ink(self.frame),
            bg_glow: Some(self.idle.fade(if solid { 0. } else { self.wash * 0.8 })),
            wallpaper_opacity: Some(if solid { 0. } else { self.wall }),
            accent: Some(self.accent),
            text: ink(self.text),
            muted: ink(self.muted),
            faint: ink(self.faint),
            ink: Some(self.on_play),
            play_bg: Some(self.play),
            play_bg_bottom: Some(self.play),
            play_color: Some(self.on_play),
            button_active_bg: Some(self.accent),
            // The brand runs from Pulse Rose to Electric Violet.
            button_active_bg_bottom: Some(if self.accent == ALL[0].accent { Color::hex(0xc22a78) } else { self.accent }),
            button_active_color: Some(if self.id == ThemeId::Vinyl { self.on_play } else { Color::hex(0xffdfe5).lerp(Color::WHITE, 0.6) }),
            ..Default::default()
        }
    }
    pub fn apply(&self, ctx: &mut Context, solid: bool) {
        ctx.theme.mirror = self.mirror();
        ctx.theme.solid = solid.then(|| self.paint(self.panel));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn contrast(a: Color, b: Color) -> f32 {
        let light = |c: Color| {
            let f = |v: f32| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
            0.2126 * f(c.r) + 0.7152 * f(c.g) + 0.0722 * f(c.b) + 0.05
        };
        let (a, b) = (light(a), light(b));
        a.max(b) / a.min(b)
    }

    #[test]
    fn text_is_readable_in_every_look() {
        for (i, m) in ALL.iter().enumerate() {
            assert_eq!(m.id as usize, i);
            for back in [m.frame, m.panel] {
                assert!(contrast(m.text, back) >= 7., "{} text", m.name);
                assert!(contrast(m.muted, back) >= 4.5, "{} muted {}", m.name, contrast(m.muted, back));
                assert!(contrast(m.accent, back) >= 3., "{} accent", m.name);
            }
            assert!(contrast(m.on_play, m.play) >= 4.5, "{} play", m.name);
        }
    }

    #[test]
    fn greys_are_grey_enough_to_be_turned_over() {
        let m = ThemeId::Pearl.meta();
        for c in [m.frame, m.panel, m.text, m.muted, m.faint] {
            assert!(c.r.max(c.g).max(c.b) - c.r.min(c.g).min(c.b) < 0.11);
        }
        for c in [m.accent, m.play, m.on_play] {
            assert!(c.r.max(c.g).max(c.b) - c.r.min(c.g).min(c.b) >= 0.11);
        }
    }
}
