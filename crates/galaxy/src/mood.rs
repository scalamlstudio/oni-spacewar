//! Sky moods (TAKOAI-155): each galaxy carries a mood preset that sets the
//! sky's palette. The first three come from Art's TAKOAI-152 exploration
//! (`design/art/space-sky/palette-rules-v1.md`); Art owns adding more and
//! tuning them. Star colours stay data-driven (spectral class); the mood
//! tints the diffuse layers, the haze and the background.

/// Index into [`MOODS`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MoodId(pub u8);

#[derive(Clone, Debug, PartialEq)]
pub struct Mood {
    pub name: &'static str,
    /// Near-black floor of the sky (sRGB hex from the palette).
    pub background: u32,
    /// Galactic band colour: the diffuse starlight is pulled towards it by `band_tint`.
    pub band: u32,
    pub band_tint: f64,
    /// Haze colours: `haze[0]` colours the emission nebulae (H II haze),
    /// `haze[1]` is blended into the diffuse glow by `haze_strength`.
    pub haze: [u32; 2],
    pub haze_strength: f64,
    /// Multiplier on `SkyParams::nebula_gain`.
    pub nebula: f64,
    /// Multiplier on `SkyParams::exposure`.
    pub exposure: f64,
}

/// The TAKOAI-152 moods. Haze strengths are the middle of the palette's ranges.
pub const MOODS: [Mood; 3] = [
    Mood {
        name: "natural",
        background: 0x101820,
        band: 0xC5B49C,
        band_tint: 0.5,
        haze: [0x805F58, 0x50656B],
        haze_strength: 0.13,
        nebula: 1.0,
        exposure: 1.0,
    },
    Mood {
        name: "void violet",
        background: 0x120D1D,
        band: 0xA891AE,
        band_tint: 0.6,
        haze: [0x75425E, 0x68425F],
        haze_strength: 0.18,
        nebula: 1.4,
        exposure: 0.9,
    },
    Mood {
        name: "pearl teal",
        background: 0x0B1A1D,
        band: 0xAFC3B4,
        band_tint: 0.6,
        haze: [0x8D7045, 0x376D69],
        haze_strength: 0.15,
        nebula: 1.15,
        exposure: 1.0,
    },
];

/// The TAKOAI-150 look: no tint, the placeholder pink H II haze, black floor.
pub const RAW: Mood = Mood {
    name: "raw",
    background: 0x000000,
    band: 0xFFFFFF,
    band_tint: 0.0,
    haze: [0xFF9FB0, 0xFFFFFF],
    haze_strength: 0.0,
    nebula: 1.0,
    exposure: 1.0,
};

impl MoodId {
    pub const NATURAL: MoodId = MoodId(0);
    pub const VOID_VIOLET: MoodId = MoodId(1);
    pub const PEARL_TEAL: MoodId = MoodId(2);
    pub fn mood(self) -> &'static Mood {
        &MOODS[self.0 as usize % MOODS.len()]
    }
}

/// sRGB hex → linear RGB (0..1).
pub fn hex_linear(hex: u32) -> [f64; 3] {
    let c = [(hex >> 16) & 0xFF, (hex >> 8) & 0xFF, hex & 0xFF];
    c.map(|v| {
        let s = v as f64 / 255.0;
        if s <= 0.04045 {
            s / 12.92
        } else {
            libm::pow((s + 0.055) / 1.055, 2.4)
        }
    })
}

/// Linear colour scaled to unit luminance.
pub fn unit_luminance(c: [f64; 3]) -> [f64; 3] {
    let y = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
    c.map(|v| v / y.max(1e-9))
}

impl Mood {
    /// Apply the band tint and haze blend to a diffuse-glow colour.
    #[inline]
    pub fn tint_glow(&self, c: [f64; 3], band: &[f64; 3], haze: &[f64; 3]) -> [f64; 3] {
        let y = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
        let t = self.band_tint;
        let h = self.haze_strength;
        [0, 1, 2].map(|i| {
            let tinted = c[i] * (1.0 - t) + y * band[i] * t;
            tinted * (1.0 - h) + y * haze[i] * h
        })
    }
}
