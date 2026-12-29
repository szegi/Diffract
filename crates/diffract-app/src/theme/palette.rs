use diffract_core::ChangeKind;
use eframe::egui::{Color32, Theme};

/// Every colour of one theme.
pub struct Palette {
    pub is_dark: bool,
    pub bg: Color32,
    pub surface: Color32,
    pub raised: Color32,
    pub hover: Color32,
    pub line: Color32,
    pub line_soft: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub faint: Color32,
    pub accent: Color32,
    pub accent_ink: Color32,
    pub add: Color32,
    pub rem: Color32,
    pub modified: Color32,
    pub reordered: Color32,
    pub moved: Color32,
    pub renamed: Color32,
    /// Stripes where one side has no line.
    pub gap: Color32,
    /// The selected difference.
    pub selected: Color32,
    pub text_selection: Color32,
    pub token_key: Color32,
    pub token_string: Color32,
    pub token_number: Color32,
    pub token_literal: Color32,
    pub token_punctuation: Color32,
}

const fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

const fn rgba(hex: u32, alpha: u8) -> Color32 {
    let color = rgb(hex);
    Color32::from_rgba_unmultiplied_const(color.r(), color.g(), color.b(), alpha)
}

static DARK: Palette = Palette {
    is_dark: true,
    bg: rgb(0x171c26),
    surface: rgb(0x1d2330),
    raised: rgb(0x252c3b),
    hover: rgb(0x2b3345),
    line: rgb(0x2f3749),
    line_soft: rgb(0x262d3c),
    text: rgb(0xd8deea),
    muted: rgb(0x8a93a8),
    faint: rgb(0x5d667b),
    accent: rgb(0x9aa8ff),
    accent_ink: rgb(0x11152a),
    add: rgb(0x56c9a0),
    rem: rgb(0xef7b8a),
    modified: rgb(0xe6b45a),
    reordered: rgb(0xb48cf0),
    moved: rgb(0x6cb6f0),
    renamed: rgb(0xee8fc8),
    gap: rgba(0xffffff, 9),
    selected: rgba(0x9aa8ff, 41),
    text_selection: rgba(0x9aa8ff, 82),
    token_key: rgb(0x9fb4ff),
    token_string: rgb(0x8fd6b6),
    token_number: rgb(0xf0b77c),
    token_literal: rgb(0xd39af0),
    token_punctuation: rgb(0x7b849a),
};

static LIGHT: Palette = Palette {
    is_dark: false,
    bg: rgb(0xeef1f6),
    surface: rgb(0xffffff),
    raised: rgb(0xf5f7fb),
    hover: rgb(0xeceff6),
    line: rgb(0xd7dce7),
    line_soft: rgb(0xe6e9f0),
    text: rgb(0x1d2433),
    muted: rgb(0x5f6a80),
    faint: rgb(0x98a1b3),
    accent: rgb(0x4b57d1),
    accent_ink: rgb(0xffffff),
    add: rgb(0x18966a),
    rem: rgb(0xd03f5b),
    modified: rgb(0xb0741a),
    reordered: rgb(0x7a4bc9),
    moved: rgb(0x1f78b8),
    renamed: rgb(0xb2427f),
    gap: rgba(0x141e3c, 13),
    selected: rgba(0x4b57d1, 26),
    text_selection: rgba(0x4b57d1, 60),
    token_key: rgb(0x3346b8),
    token_string: rgb(0x0f7a55),
    token_number: rgb(0xb05a10),
    token_literal: rgb(0x8a3fb5),
    token_punctuation: rgb(0x8b93a5),
};

impl Palette {
    pub fn of_theme(theme: Theme) -> &'static Palette {
        match theme {
            Theme::Dark => &DARK,
            Theme::Light => &LIGHT,
        }
    }

    pub fn kind(&self, kind: ChangeKind) -> Color32 {
        match kind {
            ChangeKind::Added => self.add,
            ChangeKind::Removed => self.rem,
            ChangeKind::Modified => self.modified,
            ChangeKind::Reordered => self.reordered,
            ChangeKind::Moved => self.moved,
            ChangeKind::Renamed => self.renamed,
        }
    }

    /// Background of a line or cell that belongs to a difference.
    pub fn tint(&self, color: Color32) -> Color32 {
        color.gamma_multiply(if self.is_dark { 0.12 } else { 0.10 })
    }

    /// Background of the exact characters that differ.
    pub fn mark(&self, color: Color32) -> Color32 {
        color.gamma_multiply(if self.is_dark { 0.34 } else { 0.26 })
    }
}
