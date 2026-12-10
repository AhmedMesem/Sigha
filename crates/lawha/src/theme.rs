pub type Rgba = [u8; 4];

/// The chrome is hue-free: near-black to dark grey, with no saturation of its
/// own. The accent is applied on top of this ramp, never baked into it, so a
/// large surface stays neutral and only the things the user acts on carry
/// colour.
pub const SURFACE_HEX: [u32; 9] = [
    0x0B0B0B, // sunken, below the branding layer
    0x101010, // base: the branding layer itself
    0x111112, // sidebar: branding mixed 1% with the accent
    0x161418, // canvas: branding mixed 4%
    0x101010, // row: a line, not a fill; only a selected row is filled
    0x1D1B20, // hover
    0x1D1B20, // hover, raised
    0x2C2238, // selected: branding mixed 20%
    0x111112, // field: branding mixed 1%
];

pub const STEP_SUNKEN: usize = 0;
pub const STEP_BASE: usize = 1;
pub const STEP_SIDEBAR: usize = 2;
pub const STEP_CANVAS: usize = 3;
pub const STEP_ROW: usize = 4;
pub const STEP_HOVER: usize = 5;
pub const STEP_HOVER_RAISED: usize = 6;
pub const STEP_SELECTED_RAISED: usize = 7;

pub const STEP_FIELD: usize = 8;

pub const fn surface(step: usize) -> Rgba {
    let h = SURFACE_HEX[step];
    [((h >> 16) & 0xFF) as u8, ((h >> 8) & 0xFF) as u8, (h & 0xFF) as u8, 0xFF]
}

pub const BG_BASE: Rgba = surface(STEP_BASE);

/// A wash is the accent laid over a neutral step at low alpha, which is how a
/// large surface carries the accent without being painted with it. Computed
/// here rather than written as a hex so the accent and the ramp stay the only
/// two inputs.
pub const fn wash(over: Rgba, tint: Rgba) -> Rgba {
    let a = tint[3] as u32;
    let inv = 255 - a;
    [
        ((over[0] as u32 * inv + tint[0] as u32 * a) / 255) as u8,
        ((over[1] as u32 * inv + tint[1] as u32 * a) / 255) as u8,
        ((over[2] as u32 * inv + tint[2] as u32 * a) / 255) as u8,
        0xFF,
    ]
}

/// The sidebar is the branding layer mixed 1% with the accent, like every other
/// large surface: the accent is in it, it is not a wash of it.
pub const BG_SIDEBAR: Rgba = surface(STEP_SIDEBAR);

pub const BG_CANVAS: Rgba = surface(STEP_CANVAS);

pub const BG_RAISED: Rgba = surface(STEP_ROW);

pub const BG_FIELD: Rgba = surface(STEP_FIELD);

pub const CLEAR: [f64; 4] = as_f64(BG_BASE);

const fn as_f64(c: Rgba) -> [f64; 4] {
    [
        c[0] as f64 / 255.0,
        c[1] as f64 / 255.0,
        c[2] as f64 / 255.0,
        c[3] as f64 / 255.0,
    ]
}

pub const BG_SUNKEN: Rgba = surface(STEP_SUNKEN);

pub const BG_HOVER: Rgba = surface(STEP_HOVER);

pub const BG_HOVER_RAISED: Rgba = surface(STEP_HOVER_RAISED);

pub const BG_SELECTED: Rgba = surface(STEP_SELECTED_RAISED);

pub const BG_SELECTED_RAISED: Rgba = surface(STEP_SELECTED_RAISED);

pub const BORDER_SUBTLE: Rgba = [0x4B, 0x48, 0x4E, 0xFF];

pub const BORDER_STRONG: Rgba = [0xEC, 0xEA, 0xEE, 0xFF];

pub const TEXT_PRIMARY: Rgba = [0xCD, 0xD6, 0xF4, 0xFF];

pub const TEXT_SECONDARY: Rgba = [0xA6, 0xAD, 0xC8, 0xFF];

pub const TEXT_DISABLED: Rgba = [0x6C, 0x70, 0x86, 0xFF];

/// The user's accent, at full strength: the active row, the focus ring and the
/// selection. Cyan stays the logo and the primary action colour and is not a
/// second accent.
pub const ACCENT: Rgba = [0x9A, 0x6B, 0xD8, 0xFF];
pub const ACCENT_HOVER: Rgba = [0xB1, 0x83, 0xE8, 0xFF];

/// The same accent at low strength, for large surfaces that should be tinted
/// rather than painted: a wash over the neutral ramp, not a colour of its own.
pub const ACCENT_WASH: Rgba = [0x9A, 0x6B, 0xD8, 0x24];

pub const ACCENT_PRIMARY: Rgba = [0x0B, 0xCC, 0xFB, 0xFF];

pub const ACCENT_PRIMARY_HOVER: Rgba = [0x81, 0xD8, 0xED, 0xFF];

pub const BG_OVERLAY: Rgba = [0x16, 0x14, 0x18, 0xFF];

pub const BG_OVERLAY_HOVER: Rgba = [0x1D, 0x1B, 0x20, 0xFF];

pub const BORDER_DIVIDER: Rgba = [0x4B, 0x48, 0x4E, 0xFF];

pub const TEXT_DISABLED_ON_OVERLAY: Rgba = [0x8A, 0x90, 0xA6, 0xFF];

pub const ACCENT_ON: Rgba = [0x11, 0x11, 0x1B, 0xFF];

/// The ink for a label that sits on the accent at full strength. It is darker
/// than ACCENT_ON on purpose: the text path blends a glyph against the fill it
/// sits on, so the ink that reaches the pixel is lighter than the constant, and
/// this value is the one that clears 4.5:1 once that blend is in the frame
/// rather than on paper.
pub const ACCENT_INK: Rgba = [0x02, 0x04, 0x06, 0xFF];

pub const ACCENT_SECONDARY: Rgba = [0x2E, 0x86, 0xF9, 0xFF];

pub const FOCUS_RING: Rgba = ACCENT;

pub const STATE_SUCCESS: Rgba = [0xA6, 0xE3, 0xA1, 0xFF];

pub const STATE_WARNING: Rgba = [0xFA, 0xB3, 0x87, 0xFF];

pub const STATE_ERROR: Rgba = [0xD0, 0x6D, 0x89, 0xFF];

pub const STATE_ERROR_ON_SELECTED: Rgba = [0xE4, 0xAA, 0xBB, 0xFF];

pub const SCRIM: Rgba = [0x00, 0x00, 0x00, 0xA6];

pub const TYPE_PDF: Rgba = [0xF3, 0x8B, 0xA8, 0xFF];
pub const TYPE_DOC: Rgba = [0x89, 0xB4, 0xFA, 0xFF];
pub const TYPE_TEXT: Rgba = [0xA6, 0xAD, 0xC8, 0xFF];
pub const TYPE_SHEET: Rgba = [0xA6, 0xE3, 0xA1, 0xFF];
pub const TYPE_SLIDES: Rgba = [0xFA, 0xB3, 0x87, 0xFF];
pub const TYPE_IMAGE: Rgba = [0x94, 0xE2, 0xD5, 0xFF];
pub const TYPE_AUDIO: Rgba = [0xCB, 0xA6, 0xF7, 0xFF];
pub const TYPE_VIDEO: Rgba = [0xB4, 0xBE, 0xFE, 0xFF];
pub const TYPE_MODEL: Rgba = INK_PINK;
pub const TYPE_ARCHIVE: Rgba = [0xF9, 0xE2, 0xAF, 0xFF];
pub const TYPE_FOLDER: Rgba = [0x74, 0xC7, 0xEC, 0xFF];
pub const TYPE_GENERIC: Rgba = [0xA0, 0xA6, 0xC0, 0xFF];

pub fn mix(a: Rgba, b: Rgba, t: f32) -> Rgba {
    let t = t.clamp(0.0, 1.0);
    let f = |i: usize| (b[i] as f32 + (a[i] as f32 - b[i] as f32) * t).round() as u8;
    [f(0), f(1), f(2), 0xFF]
}

pub fn hover_hairline(on: Rgba) -> Rgba {
    mix(BORDER_STRONG, on, 0.55)
}

pub const INK_RED: Rgba = [0xF3, 0x8B, 0xA8, 0xFF];
pub const INK_PEACH: Rgba = [0xFA, 0xB3, 0x87, 0xFF];
pub const INK_YELLOW: Rgba = [0xF9, 0xE2, 0xAF, 0xFF];
pub const INK_GREEN: Rgba = [0xA6, 0xE3, 0xA1, 0xFF];
pub const INK_TEAL: Rgba = [0x94, 0xE2, 0xD5, 0xFF];
pub const INK_SKY: Rgba = [0x89, 0xDC, 0xEB, 0xFF];
pub const INK_SAPPHIRE: Rgba = [0x74, 0xC7, 0xEC, 0xFF];
pub const INK_BLUE: Rgba = [0x89, 0xB4, 0xFA, 0xFF];
pub const INK_LAVENDER: Rgba = [0xB4, 0xBE, 0xFE, 0xFF];
pub const INK_MAUVE: Rgba = [0xCB, 0xA6, 0xF7, 0xFF];
pub const INK_PINK: Rgba = [0xF5, 0xC2, 0xE7, 0xFF];
pub const INK_GREY: Rgba = TYPE_GENERIC;

pub const TYPE_TOKENS: [(&str, Rgba); 12] = [
    ("pdf", TYPE_PDF),
    ("doc", TYPE_DOC),
    ("text", TYPE_TEXT),
    ("sheet", TYPE_SHEET),
    ("slides", TYPE_SLIDES),
    ("image", TYPE_IMAGE),
    ("audio", TYPE_AUDIO),
    ("video", TYPE_VIDEO),
    ("model", TYPE_MODEL),
    ("archive", TYPE_ARCHIVE),
    ("folder", TYPE_FOLDER),
    ("generic", TYPE_GENERIC),
];

pub const TOKENS: [(&str, Rgba); 24] = [
    ("bg.base", BG_BASE),
    ("bg.sidebar", BG_SIDEBAR),
    ("bg.canvas", BG_CANVAS),
    ("bg.field", BG_FIELD),
    ("bg.raised", BG_RAISED),
    ("bg.sunken", BG_SUNKEN),
    ("bg.hover", BG_HOVER),
    ("bg.hover.raised", BG_HOVER_RAISED),
    ("bg.selected", BG_SELECTED),
    ("bg.selected.raised", BG_SELECTED_RAISED),
    ("border.subtle", BORDER_SUBTLE),
    ("border.strong", BORDER_STRONG),
    ("text.primary", TEXT_PRIMARY),
    ("text.secondary", TEXT_SECONDARY),
    ("text.disabled", TEXT_DISABLED),
    ("accent.primary", ACCENT_PRIMARY),
    ("accent.primary.hover", ACCENT_PRIMARY_HOVER),
    ("accent.on", ACCENT_ON),
    ("accent.secondary", ACCENT_SECONDARY),
    ("focus.ring", FOCUS_RING),
    ("state.success", STATE_SUCCESS),
    ("state.warning", STATE_WARNING),
    ("state.error", STATE_ERROR),
    ("scrim", SCRIM),
];

pub fn token(name: &str) -> Option<Rgba> {
    TOKENS.iter().find(|(n, _)| *n == name).map(|(_, c)| *c)
}

pub fn color(name: &str) -> Option<[f32; 4]> {
    token(name).map(|c| sigha_raster::draw::rgba(c[0], c[1], c[2], c[3]))
}

pub fn caption(selected: bool) -> Rgba {
    if selected {
        TEXT_PRIMARY
    } else {
        TEXT_SECONDARY
    }
}
