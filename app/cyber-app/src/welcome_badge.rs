use crate::data::Tone;
use crate::onboard;
use crate::welcome::{Check, Welcome};

pub const APP: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Engine {
    Checking,
    Missing,
    Version(String),
    Old(Option<String>),
    Unknown,
}

impl Engine {
    pub fn of(w: Option<&Welcome>) -> Engine {
        let Some(w) = w else {
            return Engine::Checking;
        };
        let version = w
            .engine
            .as_ref()
            .and_then(|e| e.version.as_deref())
            .map(onboard::bare_version);
        let asking = w.checking || w.engine_run.is_some();
        match (&w.check, &w.engine, version) {
            (Check::TooOld, _, Some(v)) => Engine::Old(Some(v)),
            (Check::TooOld, _, None) if asking => Engine::Checking,
            (Check::TooOld, _, None) => Engine::Old(None),
            (_, None, _) => Engine::Missing,
            (_, Some(_), Some(v)) => Engine::Version(v),
            (_, Some(_), None) if asking => Engine::Checking,
            (_, Some(_), None) => Engine::Unknown,
        }
    }

    pub fn value(&self) -> String {
        match self {
            Engine::Checking => "···".to_owned(),
            Engine::Missing => "NOT INSTALLED".to_owned(),
            Engine::Version(v) | Engine::Old(Some(v)) => v.clone(),
            Engine::Old(None) => "OLD".to_owned(),
            Engine::Unknown => "UNKNOWN".to_owned(),
        }
    }

    pub fn tone(&self) -> Option<Tone> {
        matches!(self, Engine::Old(_)).then_some(Tone::Warn)
    }

    pub fn spoken(&self) -> String {
        match self {
            Engine::Checking => "engine being checked".to_owned(),
            Engine::Missing => "engine not installed".to_owned(),
            Engine::Version(v) => format!("engine {v}"),
            Engine::Old(Some(v)) => format!("engine {v}, older than this app can use"),
            Engine::Old(None) => "engine older than this app can use".to_owned(),
            Engine::Unknown => "engine version unknown".to_owned(),
        }
    }
}

pub fn label(engine: &Engine) -> String {
    format!("Cyber app {APP}, {}", engine.spoken())
}
