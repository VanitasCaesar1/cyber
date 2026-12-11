use std::collections::BTreeMap;
use std::fmt;
use std::sync::OnceLock;

use serde::Deserialize;
use serde_json::{Map, Value};

pub const DESKTOP_THEME_FORMAT: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Rgba(pub u32);

impl Rgba {
    fn channels(self) -> [u8; 4] {
        self.0.to_be_bytes()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Appearance {
    Light,
    Dark,
}

pub fn parse_colour(text: &str) -> Option<Rgba> {
    let hex = text.strip_prefix('#')?;
    if !hex.is_ascii() || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    match hex.len() {
        6 => u32::from_str_radix(hex, 16)
            .ok()
            .map(|v| Rgba(v << 8 | 0xff)),
        8 => u32::from_str_radix(hex, 16).ok().map(Rgba),
        _ => None,
    }
}

macro_rules! colors {
    ($($variant:ident => $field:ident),* $(,)?) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum ColorField {
            $( $variant, )*
        }

        impl ColorField {
            pub const ALL: [ColorField; 28] = [$(ColorField::$variant),*];

            pub fn name(self) -> &'static str {
                match self {
                    $( ColorField::$variant => stringify!($field), )*
                }
            }
        }

        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub struct Colors {
            $( pub $field: Rgba, )*
        }

        impl Colors {
            pub fn get(&self, field: ColorField) -> Rgba {
                match field {
                    $( ColorField::$variant => self.$field, )*
                }
            }

            const BLANK: Colors = Colors { $( $field: Rgba(0), )* };

            fn set(&mut self, field: ColorField, value: Rgba) {
                match field {
                    $( ColorField::$variant => self.$field = value, )*
                }
            }
        }
    };
}

colors! {
    Window => window,
    Dock => dock,
    Centre => centre,
    TitleBar => title_bar,
    StatusBar => status_bar,
    TabBar => tab_bar,
    TabActive => tab_active,
    TabInactive => tab_inactive,
    Elevated => elevated,
    Text => text,
    TextMuted => text_muted,
    TextPlaceholder => text_placeholder,
    TextAccent => text_accent,
    Border => border,
    BorderVariant => border_variant,
    Focus => focus,
    SelectedOutline => selected_outline,
    Hover => hover,
    Selected => selected,
    Deleted => deleted,
    DeletedBackground => deleted_background,
    Created => created,
    CreatedBackground => created_background,
    Error => error,
    Warning => warning,
    Success => success,
    SearchMatch => search_match,
    ScrollbarThumb => scrollbar_thumb,
}

use ColorField as F;

pub const STYLE_KEYS: [(&str, &[ColorField]); 31] = [
    ("panel.background", &[F::Dock]),
    ("editor.background", &[F::Centre]),
    ("elevated_surface.background", &[F::Elevated]),
    ("surface.background", &[F::Dock, F::Elevated]),
    ("background", &[F::Window, F::Centre]),
    ("title_bar.background", &[F::TitleBar]),
    ("status_bar.background", &[F::StatusBar]),
    ("tab_bar.background", &[F::TabBar]),
    ("tab.active_background", &[F::TabActive]),
    ("tab.inactive_background", &[F::TabInactive]),
    ("text", &[F::Text]),
    ("text.muted", &[F::TextMuted]),
    ("text.placeholder", &[F::TextPlaceholder]),
    ("text.accent", &[F::TextAccent]),
    ("border", &[F::Border]),
    ("border.variant", &[F::BorderVariant]),
    ("border.focused", &[F::Focus]),
    ("border.selected", &[F::SelectedOutline]),
    ("ghost_element.hover", &[F::Hover]),
    ("element.hover", &[F::Hover]),
    ("ghost_element.selected", &[F::Selected]),
    ("element.selected", &[F::Selected]),
    ("deleted", &[F::Deleted]),
    ("deleted.background", &[F::DeletedBackground]),
    ("created", &[F::Created]),
    ("created.background", &[F::CreatedBackground]),
    ("error", &[F::Error]),
    ("warning", &[F::Warning]),
    ("success", &[F::Success]),
    ("search.match_background", &[F::SearchMatch]),
    ("scrollbar.thumb.background", &[F::ScrollbarThumb]),
];

fn is_style_key(key: &str) -> bool {
    STYLE_KEYS.iter().any(|(k, _)| *k == key)
}

fn pick(style: &Map<String, Value>, field: ColorField) -> Option<Rgba> {
    STYLE_KEYS
        .iter()
        .filter(|(_, fields)| fields.contains(&field))
        .find_map(|(key, _)| {
            style
                .get(*key)
                .and_then(Value::as_str)
                .and_then(parse_colour)
        })
}

impl Colors {
    fn resolve(
        style: &Map<String, Value>,
        fallback: Option<&Colors>,
        warnings: &mut Vec<String>,
    ) -> Colors {
        let mut colors = fallback.copied().unwrap_or(Colors::BLANK);
        for field in ColorField::ALL {
            match pick(style, field) {
                Some(c) => colors.set(field, c),
                None => {
                    let keys: Vec<&str> = STYLE_KEYS
                        .iter()
                        .filter(|(_, f)| f.contains(&field))
                        .map(|(k, _)| *k)
                        .collect();
                    warnings.push(format!(
                        "no colour for {} (style keys {}): using the built-in theme's",
                        field.name(),
                        keys.join(", ")
                    ));
                }
            }
        }
        colors
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Theme {
    pub name: String,
    pub appearance: Appearance,
    pub colors: Colors,
    pub font_family: Option<String>,
    pub font_size: f32,
    pub warnings: Vec<String>,
}

const LIGHT_JSON: &str = include_str!("../themes/cyber-light.json");
const DARK_JSON: &str = include_str!("../themes/cyber-dark.json");

pub fn builtin() -> [Theme; 2] {
    static CACHE: OnceLock<[Theme; 2]> = OnceLock::new();
    CACHE
        .get_or_init(|| {
            let load = |text: &str| {
                let file: DesktopThemeFile =
                    serde_json::from_str(text).expect("built-in theme file is valid");
                file.themes_with(false).remove(0)
            };
            [load(LIGHT_JSON), load(DARK_JSON)]
        })
        .clone()
}

fn builtin_for(appearance: Appearance) -> Theme {
    let [light, dark] = builtin();
    match appearance {
        Appearance::Light => light,
        Appearance::Dark => dark,
    }
}

struct CyberSettings {
    font_family: Option<String>,
    font_size: f32,
}

impl CyberSettings {
    fn none() -> Self {
        CyberSettings {
            font_family: None,
            font_size: 13.0,
        }
    }
}

fn make_theme(
    name: &str,
    appearance: Appearance,
    style: &Map<String, Value>,
    cyber: CyberSettings,
    mut warnings: Vec<String>,
    with_fallback: bool,
) -> Theme {
    for (key, _) in STYLE_KEYS {
        if let Some(v) = style.get(key) {
            if v.as_str().and_then(parse_colour).is_none() {
                warnings.push(format!(
                    "style `{key}` is not a colour (#rrggbb or #rrggbbaa): treated as missing"
                ));
            }
        }
    }
    let fallback = with_fallback.then(|| builtin_for(appearance).colors);
    let colors = Colors::resolve(style, fallback.as_ref(), &mut warnings);
    Theme {
        name: name.to_string(),
        appearance,
        colors,
        font_family: cyber.font_family,
        font_size: cyber.font_size,
        warnings,
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DesktopThemeFile {
    pub name: String,
    pub author: String,
    pub themes: Vec<DesktopTheme>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DesktopTheme {
    pub name: String,
    pub appearance: Appearance,
    pub style: DesktopStyle,
    pub cyber: Option<DesktopCyber>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DesktopCyber {
    pub font_family: Option<String>,
    pub font_size: Option<f64>,
}

impl Eq for DesktopCyber {}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DesktopStyle(pub BTreeMap<String, String>);

impl<'de> Deserialize<'de> for DesktopStyle {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        struct Walk;
        impl<'de> serde::de::Visitor<'de> for Walk {
            type Value = DesktopStyle;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("an object of style keys and colours")
            }

            fn visit_map<A: serde::de::MapAccess<'de>>(
                self,
                mut map: A,
            ) -> std::result::Result<DesktopStyle, A::Error> {
                use serde::de::Error;
                let mut out = BTreeMap::new();
                while let Some(key) = map.next_key::<String>()? {
                    if !is_style_key(&key) {
                        return Err(A::Error::custom(format!("unknown style key `{key}`")));
                    }
                    let value: String = map.next_value()?;
                    if out.insert(key.clone(), value).is_some() {
                        return Err(A::Error::custom(format!("duplicate style key `{key}`")));
                    }
                }
                Ok(DesktopStyle(out))
            }
        }
        d.deserialize_map(Walk)
    }
}

impl DesktopStyle {
    fn to_map(&self) -> Map<String, Value> {
        self.0
            .iter()
            .map(|(k, v)| (k.clone(), Value::String(v.clone())))
            .collect()
    }
}

pub fn check_desktop_theme(text: &str) -> std::result::Result<DesktopThemeFile, String> {
    let file: DesktopThemeFile =
        serde_json::from_str(text).map_err(|e| format!("theme.json: {e}"))?;
    let bad = |what: String| Err(format!("theme.json: {what}"));
    if file.name.chars().count() > 64 {
        return bad("`name` is longer than 64 characters".into());
    }
    if file.author.chars().count() > 128 {
        return bad("`author` is longer than 128 characters".into());
    }
    if file.themes.is_empty() || file.themes.len() > 16 {
        return bad("`themes` must hold 1 to 16 themes".into());
    }
    for (i, t) in file.themes.iter().enumerate() {
        if t.name.is_empty() || t.name.chars().count() > 64 {
            return bad(format!("themes[{i}].name must be 1 to 64 characters"));
        }
        for (key, v) in &t.style.0 {
            if parse_colour(v).is_none() {
                return bad(format!(
                    "themes[{i}].style.{key}: `{}` is not a colour (#rrggbb or #rrggbbaa)",
                    truncate(v, 40)
                ));
            }
        }
        if let Some(h) = &t.cyber {
            if let Some(f) = &h.font_family {
                let ok = !f.is_empty()
                    && f.chars().count() <= 64
                    && f.chars()
                        .all(|c| c.is_alphanumeric() || c == ' ' || c == '-');
                if !ok {
                    return bad(format!(
                        "themes[{i}].cyber.font_family must be 1 to 64 letters, digits, spaces and hyphens"
                    ));
                }
            }
            if let Some(n) = h.font_size {
                if !(10.0..=24.0).contains(&n) {
                    return bad(format!("themes[{i}].cyber.font_size must be from 10 to 24"));
                }
            }
        }
    }
    for (label, value) in file.decoded_strings() {
        crate::packs::files::check_text(&label, value.as_bytes())?;
    }
    Ok(file)
}

impl DesktopThemeFile {
    pub fn decoded_strings(&self) -> Vec<(String, &str)> {
        let mut out = vec![
            ("theme.json: name".to_string(), self.name.as_str()),
            ("theme.json: author".to_string(), self.author.as_str()),
        ];
        for (i, t) in self.themes.iter().enumerate() {
            out.push((format!("theme.json: themes[{i}].name"), t.name.as_str()));
            for (key, v) in &t.style.0 {
                let place = format!("theme.json: themes[{i}].style.{key}");
                out.push((place.clone(), key.as_str()));
                out.push((place, v.as_str()));
            }
            if let Some(f) = t.cyber.as_ref().and_then(|h| h.font_family.as_deref()) {
                out.push((format!("theme.json: themes[{i}].cyber.font_family"), f));
            }
        }
        out
    }

    pub fn themes(&self) -> Vec<Theme> {
        self.themes_with(true)
    }

    fn themes_with(&self, fallback: bool) -> Vec<Theme> {
        self.themes
            .iter()
            .map(|t| {
                let mut h = CyberSettings::none();
                if let Some(d) = &t.cyber {
                    h.font_family = d.font_family.clone();
                    if let Some(n) = d.font_size {
                        h.font_size = n as f32;
                    }
                }
                make_theme(
                    &t.name,
                    t.appearance,
                    &t.style.to_map(),
                    h,
                    Vec::new(),
                    fallback,
                )
            })
            .collect()
    }
}

fn truncate(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        text.to_string()
    } else {
        let head: String = text.chars().take(max).collect();
        format!("{head}...")
    }
}

fn over(fg: [u8; 4], bg: [f64; 3]) -> [f64; 3] {
    let a = f64::from(fg[3]) / 255.0;
    let mut out = [0.0; 3];
    for i in 0..3 {
        out[i] = f64::from(fg[i]) * a + bg[i] * (1.0 - a);
    }
    out
}

fn luminance(c: [f64; 3]) -> f64 {
    let lin = |v: f64| {
        let v = v / 255.0;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * lin(c[0]) + 0.7152 * lin(c[1]) + 0.0722 * lin(c[2])
}

pub fn contrast(a: Rgba, b: Rgba, window: Rgba, appearance: Appearance) -> f32 {
    let base = match appearance {
        Appearance::Light => [255.0; 3],
        Appearance::Dark => [0.0; 3],
    };
    let w = over(window.channels(), base);
    let la = luminance(over(a.channels(), w));
    let lb = luminance(over(b.channels(), w));
    let (hi, lo) = if la > lb { (la, lb) } else { (lb, la) };
    ((hi + 0.05) / (lo + 0.05)) as f32
}

#[cfg(test)]
mod tests;
