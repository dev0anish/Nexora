// Appearance settings: color mode (system, light, dark, pure black), accent
// color and window styling. libadwaita follows the system accent color, so
// custom accents are applied by overriding the theme's named colors in a
// dedicated CSS provider.

use gtk::gdk;
use std::cell::RefCell;

pub const ACCENTS: &[(&str, &str, &str)] = &[
    ("blue", "Blue", "#3584e4"),
    ("teal", "Teal", "#2190a4"),
    ("green", "Green", "#2ec27e"),
    ("yellow", "Yellow", "#e5a50a"),
    ("orange", "Orange", "#e66100"),
    ("red", "Red", "#e01b24"),
    ("pink", "Pink", "#d56199"),
    ("purple", "Purple", "#9141ac"),
    ("slate", "Slate", "#6f8396"),
];

pub const MODES: &[(&str, &str)] = &[
    ("system", "System"),
    ("light", "Light"),
    ("dark", "Dark"),
    ("black", "Black"),
];

thread_local! {
    static PROVIDER: RefCell<Option<gtk::CssProvider>> = const { RefCell::new(None) };
}

fn provider() -> gtk::CssProvider {
    PROVIDER.with(|cell| {
        if let Some(p) = cell.borrow().as_ref() {
            return p.clone();
        }
        let p = gtk::CssProvider::new();
        if let Some(display) = gdk::Display::default() {
            gtk::style_context_add_provider_for_display(
                &display,
                &p,
                gtk::STYLE_PROVIDER_PRIORITY_APPLICATION + 1,
            );
        }
        *cell.borrow_mut() = Some(p.clone());
        p
    })
}

fn parse_hex(hex: &str) -> Option<(u8, u8, u8)> {
    let h = hex.strip_prefix('#')?;
    if h.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&h[0..2], 16).ok()?;
    let g = u8::from_str_radix(&h[2..4], 16).ok()?;
    let b = u8::from_str_radix(&h[4..6], 16).ok()?;
    Some((r, g, b))
}

fn mix((r, g, b): (u8, u8, u8), target: u8, t: f64) -> (u8, u8, u8) {
    let f = |c: u8| {
        (c as f64 + (target as f64 - c as f64) * t)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    (f(r), f(g), f(b))
}

fn hex_of((r, g, b): (u8, u8, u8)) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

/// Resolve a stored accent (preset key or #rrggbb) to a hex color.
pub fn resolve_accent(accent: &str) -> String {
    if parse_hex(accent).is_some() {
        return accent.to_ascii_lowercase();
    }
    ACCENTS
        .iter()
        .find(|(k, _, _)| *k == accent)
        .map(|(_, _, h)| (*h).to_string())
        .unwrap_or_else(|| "#3584e4".to_string())
}

pub fn accent_label(accent: &str) -> String {
    if let Some((_, name, _)) = ACCENTS.iter().find(|(k, _, _)| *k == accent) {
        return (*name).to_string();
    }
    let hex = resolve_accent(accent);
    if let Some((_, name, _)) = ACCENTS
        .iter()
        .find(|(_, _, h)| h.eq_ignore_ascii_case(&hex))
    {
        return (*name).to_string();
    }
    format!("Custom ({})", hex.to_uppercase())
}

pub fn rgba_of(hex: &str) -> gdk::RGBA {
    gdk::RGBA::parse(resolve_accent(hex)).unwrap_or(gdk::RGBA::new(0.208, 0.518, 0.894, 1.0))
}

pub fn hex_of_rgba(c: &gdk::RGBA) -> String {
    let f = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    format!("#{:02x}{:02x}{:02x}", f(c.red()), f(c.green()), f(c.blue()))
}

/// Foreground color (black or white) that reads well on the accent color.
pub fn accent_foreground(hex: &str) -> String {
    let (r, g, b) = parse_hex(&resolve_accent(hex)).unwrap_or((0x35, 0x84, 0xe4));
    let luma = 0.2126 * r as f64 + 0.7152 * g as f64 + 0.0722 * b as f64;
    if luma > 150.0 {
        "#000000".to_string()
    } else {
        "#ffffff".to_string()
    }
}

/// Apply the saved color mode and accent color to the whole application.
pub fn apply(theme: &str, accent: &str) {
    let manager = adw::StyleManager::default();
    let scheme = match theme {
        "light" => adw::ColorScheme::ForceLight,
        "dark" | "black" => adw::ColorScheme::ForceDark,
        _ => adw::ColorScheme::Default,
    };
    manager.set_color_scheme(scheme);
    let dark = match theme {
        "light" => false,
        "dark" | "black" => true,
        _ => manager.is_dark(),
    };
    let hex = resolve_accent(accent);
    let (r, g, b) = parse_hex(&hex).unwrap_or((0x35, 0x84, 0xe4));
    let fg = accent_foreground(&hex);
    let accent_color = if dark {
        hex_of(mix((r, g, b), 255, 0.45))
    } else {
        hex_of(mix((r, g, b), 0, 0.28))
    };

    let mut css = format!(
        "@define-color accent_bg_color {hex};\n\
         @define-color accent_fg_color {fg};\n\
         @define-color accent_color {accent_color};\n"
    );
    if theme == "black" {
        css.push_str(
            "@define-color window_bg_color #000000;\n\
             @define-color window_fg_color #ffffff;\n\
             @define-color view_bg_color #000000;\n\
             @define-color view_fg_color #ffffff;\n\
             @define-color headerbar_bg_color #000000;\n\
             @define-color headerbar_fg_color #ffffff;\n\
             @define-color headerbar_backdrop_color #000000;\n\
             @define-color headerbar_shade_color rgba(255, 255, 255, 0.08);\n\
             @define-color headerbar_darker_shade_color rgba(255, 255, 255, 0.05);\n\
             @define-color sidebar_bg_color #000000;\n\
             @define-color sidebar_fg_color #ffffff;\n\
             @define-color sidebar_backdrop_color #000000;\n\
             @define-color secondary_sidebar_bg_color #000000;\n\
             @define-color secondary_sidebar_fg_color #ffffff;\n\
             @define-color secondary_sidebar_backdrop_color #000000;\n\
             @define-color card_bg_color #0b0b0c;\n\
             @define-color card_fg_color #ffffff;\n\
             @define-color card_shade_color rgba(255, 255, 255, 0.08);\n\
             @define-color dialog_bg_color #000000;\n\
             @define-color dialog_fg_color #ffffff;\n\
             @define-color popover_bg_color #0d0d0e;\n\
             @define-color popover_fg_color #ffffff;\n\
             @define-color popover_shade_color rgba(255, 255, 255, 0.08);\n\
             @define-color thumbnail_bg_color #0b0b0c;\n\
             @define-color thumbnail_fg_color #ffffff;\n\
             @define-color shade_color rgba(255, 255, 255, 0.06);\n",
        );
    }
    provider().load_from_string(&css);
}
