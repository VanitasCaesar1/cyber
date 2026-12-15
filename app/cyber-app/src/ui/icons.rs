use rune::{Color, El, Icon as Svg};

use crate::tokens::Tokens;

pub const STROKE: f32 = 1.2;
pub const GRID: f32 = 24.0;
const DRAWN: f32 = 1.5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Search,
    Bell,
    Plus,
    Minus,
    Fit,
    Open,
    Copy,
    Close,
    Chevron,
    Home,
    Loadout,
    Activity,
    Settings,
    Sidebar,
    General,
    Agents,
    Learning,
    Schedule,
    Chips,
    Advanced,
    Done,
    Warning,
    Failed,
    Info,
    Memory,
    Notes,
    Sessions,
    Refresh,
}

impl Icon {
    pub const ALL: [Icon; 28] = [
        Icon::Search,
        Icon::Bell,
        Icon::Plus,
        Icon::Minus,
        Icon::Fit,
        Icon::Open,
        Icon::Copy,
        Icon::Close,
        Icon::Chevron,
        Icon::Home,
        Icon::Loadout,
        Icon::Activity,
        Icon::Settings,
        Icon::Sidebar,
        Icon::General,
        Icon::Agents,
        Icon::Learning,
        Icon::Schedule,
        Icon::Chips,
        Icon::Advanced,
        Icon::Done,
        Icon::Warning,
        Icon::Failed,
        Icon::Info,
        Icon::Memory,
        Icon::Notes,
        Icon::Sessions,
        Icon::Refresh,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Icon::Search => "Search",
            Icon::Bell => "Bell",
            Icon::Plus => "Plus",
            Icon::Minus => "Minus",
            Icon::Fit => "Fit",
            Icon::Open => "Open",
            Icon::Copy => "Copy",
            Icon::Close => "Close",
            Icon::Chevron => "Chevron",
            Icon::Home => "Home",
            Icon::Loadout => "Chips",
            Icon::Activity => "Activity",
            Icon::Settings => "Settings",
            Icon::Sidebar => "Sidebar",
            Icon::General => "General",
            Icon::Agents => "Agents",
            Icon::Learning => "Learning",
            Icon::Schedule => "Schedule",
            Icon::Chips => "Session start",
            Icon::Advanced => "Advanced",
            Icon::Done => "Done",
            Icon::Warning => "Warning",
            Icon::Failed => "Failed",
            Icon::Info => "Info",
            Icon::Memory => "Memory",
            Icon::Notes => "Notes",
            Icon::Sessions => "Sessions",
            Icon::Refresh => "Refresh",
        }
    }

    pub fn svg(self) -> &'static Svg {
        match self {
            Icon::Search => &SEARCH,
            Icon::Bell => &BELL,
            Icon::Plus => &PLUS,
            Icon::Minus => &MINUS,
            Icon::Fit => &FIT,
            Icon::Open => &OPEN,
            Icon::Copy => &COPY,
            Icon::Close => &CLOSE,
            Icon::Chevron => &CHEVRON,
            Icon::Home => &HOME,
            Icon::Loadout => &LOADOUT,
            Icon::Activity => &SCHEDULE,
            Icon::Settings => &SETTINGS,
            Icon::Sidebar => &SIDEBAR,
            Icon::General => &GENERAL,
            Icon::Agents => &AGENTS,
            Icon::Learning => &LEARNING,
            Icon::Schedule => &SCHEDULE,
            Icon::Chips => &CHIPS,
            Icon::Advanced => &ADVANCED,
            Icon::Done => &DONE,
            Icon::Warning => &WARNING,
            Icon::Failed => &FAILED,
            Icon::Info => &INFO,
            Icon::Memory => &MEMORY,
            Icon::Notes => &NOTES,
            Icon::Sessions => &SESSIONS,
            Icon::Refresh => &REFRESH,
        }
    }
}

macro_rules! hugeicons {
    ($($name:ident = $file:literal;)*) => {
        $(static $name: Svg = Svg::svg(
            concat!("hugeicons-", $file),
            include_str!(concat!("../../icons/", $file, ".svg")),
        );)*
    };
}

hugeicons! {
    SEARCH = "search-01";
    BELL = "notification-03";
    PLUS = "add-01";
    MINUS = "minus-sign";
    FIT = "full-screen";
    OPEN = "arrow-up-right-01";
    COPY = "copy-01";
    CLOSE = "cancel-01";
    CHEVRON = "arrow-right-01";
    HOME = "home-03";
    LOADOUT = "layers-01";
    SETTINGS = "sliders-horizontal";
    SIDEBAR = "sidebar-left";
    GENERAL = "settings-02";
    AGENTS = "bot";
    LEARNING = "mortarboard-02";
    SCHEDULE = "calendar-clock";
    CHIPS = "cpu";
    ADVANCED = "wrench-01";
    DONE = "checkmark-circle-02";
    WARNING = "alert-02";
    FAILED = "alert-circle";
    INFO = "information-circle";
    MEMORY = "ai-brain-01";
    NOTES = "note-01";
    SESSIONS = "bubble-chat";
    REFRESH = "refresh";
}

static CLAUDE_CODE: Svg = Svg::svg("lobe-claude", include_str!("../../icons/agents/claude.svg"));
static CODEX: Svg = Svg::svg("lobe-codex", include_str!("../../icons/agents/codex.svg"));
static CURSOR: Svg = Svg::svg("lobe-cursor", include_str!("../../icons/agents/cursor.svg"));
static OPENCODE: Svg = Svg::svg(
    "lobe-opencode",
    include_str!("../../icons/agents/opencode.svg"),
);

static TICK: Svg = Svg::svg("cyber-tick", include_str!("../../icons/tick.svg"));

pub fn drawings() -> impl Iterator<Item = &'static Svg> {
    let mut seen: Vec<*const Svg> = Vec::new();
    Icon::ALL
        .iter()
        .map(|icon| icon.svg())
        .chain([&CLAUDE_CODE, &CODEX, &CURSOR, &OPENCODE, &TICK])
        .filter(move |svg| {
            let at: *const Svg = *svg;
            let new = !seen.contains(&at);
            seen.push(at);
            new
        })
}

pub fn tick_glyph(ink: Color, size: f32) -> El {
    glyph(&TICK, ink, size)
}

pub fn agent_svg(tool: &str) -> Option<&'static Svg> {
    match tool {
        "claude-code" => Some(&CLAUDE_CODE),
        "codex" => Some(&CODEX),
        "cursor" => Some(&CURSOR),
        "opencode" => Some(&OPENCODE),
        _ => None,
    }
}

pub fn stroke_scale(size: f32) -> f32 {
    STROKE * GRID / (DRAWN * size.max(1.0))
}

pub fn icon(icon: Icon, ink: Color, size: f32) -> El {
    glyph(icon.svg(), ink, size)
}

pub fn glyph(svg: &'static Svg, ink: Color, size: f32) -> El {
    rune::icon(svg, size)
        .color(ink)
        .icon_stroke_scale(stroke_scale(size))
        .a11y_hidden()
}

pub fn search_glyph(t: &Tokens) -> El {
    icon(Icon::Search, t.text, 18.0)
}

pub fn bell_glyph(t: &Tokens) -> El {
    icon(Icon::Bell, t.text, 18.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_has_a_distinct_name() {
        assert_eq!(Icon::ALL.len(), 28);
        let mut names: Vec<&str> = Icon::ALL.iter().map(|i| i.name()).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), Icon::ALL.len());
    }

    #[test]
    fn every_icon_is_a_hugeicons_drawing_on_the_24_point_grid() {
        for i in Icon::ALL {
            let svg = i.svg();
            assert!(svg.name.starts_with("hugeicons-"), "{}", i.name());
            assert_eq!(svg.view_box(), Some([0.0, 0.0, GRID, GRID]), "{}", i.name());
            assert!(svg.body.contains("stroke=\"currentColor\""), "{}", i.name());
        }
    }

    #[test]
    fn the_agent_marks_are_filled_drawings_on_the_24_point_grid() {
        for tool in ["claude-code", "codex", "cursor", "opencode"] {
            let svg = agent_svg(tool).unwrap();
            assert_eq!(svg.view_box(), Some([0.0, 0.0, GRID, GRID]), "{tool}");
            assert!(svg.body.contains("fill=\"currentColor\""), "{tool}");
            assert!(!svg.body.contains("<title"), "{tool}");
        }
        assert!(agent_svg("gemini").is_none());
    }

    #[test]
    fn drawings_hold_every_icon_mark_and_the_tick_once() {
        let mut names: Vec<&str> = drawings().map(|svg| svg.name).collect();
        for icon in Icon::ALL {
            assert!(names.contains(&icon.svg().name), "{}", icon.name());
        }
        for mark in [&CLAUDE_CODE, &CODEX, &CURSOR, &OPENCODE, &TICK] {
            assert!(names.contains(&mark.name), "{}", mark.name);
        }
        let all = names.len();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), all);
    }

    #[test]
    fn the_tick_is_a_stroked_drawing_on_the_24_point_grid() {
        assert_eq!(TICK.view_box(), Some([0.0, 0.0, GRID, GRID]));
        assert!(TICK.body.contains("stroke=\"currentColor\""));
    }

    #[test]
    fn the_agent_marks_ship_with_their_licence() {
        let licence = include_str!("../../icons/agents/LICENSE");
        assert!(licence.starts_with("MIT License"));
        assert!(licence.contains("LobeHub"));
    }

    #[test]
    fn the_drawn_stroke_lands_near_the_same_width_at_every_size() {
        for size in [12.0, 14.0, 16.0, 18.0] {
            let on_screen = DRAWN * stroke_scale(size) * size / GRID;
            assert!((on_screen - STROKE).abs() < 1e-4, "{size}");
        }
    }

    #[test]
    fn the_licence_ships_beside_the_drawings() {
        let licence = include_str!("../../icons/LICENSE");
        assert!(licence.starts_with("MIT License"));
        assert!(licence.contains("Hugeicons"));
    }
}
