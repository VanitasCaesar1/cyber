use std::fmt;

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use time::format_description::FormatItem;
use time::macros::format_description;
use time::{OffsetDateTime, PrimitiveDateTime};

use super::ContractError;

macro_rules! string_newtype {
    ($name:ident) => {
        impl $name {
            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(&self.0)
            }
        }

        impl Serialize for $name {
            fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
                s.serialize_str(&self.0)
            }
        }

        impl<'de> Deserialize<'de> for $name {
            fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
                let s = String::deserialize(d)?;
                $name::try_from(s).map_err(serde::de::Error::custom)
            }
        }
    };
}

fn err(message: impl Into<String>) -> ContractError {
    ContractError(message.into())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Protocol(String);

impl Default for Protocol {
    fn default() -> Self {
        Protocol(crate::PROTOCOL.to_string())
    }
}

impl TryFrom<String> for Protocol {
    type Error = ContractError;
    fn try_from(s: String) -> Result<Self, ContractError> {
        crate::records::check_protocol(Some(s.clone())).map_err(|e| err(e.to_string()))?;
        Ok(Protocol(s))
    }
}
string_newtype!(Protocol);

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Ulid(String);

impl TryFrom<String> for Ulid {
    type Error = ContractError;
    fn try_from(s: String) -> Result<Self, ContractError> {
        let ok = s.len() == 26
            && s.starts_with(|c: char| ('0'..='7').contains(&c))
            && s.bytes()
                .all(|b| b.is_ascii_digit() || (b.is_ascii_uppercase() && !b"ILOU".contains(&b)));
        if ok {
            Ok(Ulid(s))
        } else {
            Err(err(format!("not a ULID: {s:?}")))
        }
    }
}
string_newtype!(Ulid);

pub type MemberId = Ulid;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Slug(String);

impl TryFrom<String> for Slug {
    type Error = ContractError;
    fn try_from(s: String) -> Result<Self, ContractError> {
        if s.len() <= 40 && crate::packs::files::is_slug(&s) {
            Ok(Slug(s))
        } else {
            Err(err(format!("not a slug: {s:?}")))
        }
    }
}
string_newtype!(Slug);

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Stream {
    Team(Slug),
    Member(MemberId),
    Inbox(MemberId),
    Fleet(Ulid),
}

impl Stream {
    pub fn kind(&self) -> &'static str {
        match self {
            Stream::Team(_) => "team",
            Stream::Member(_) => "member",
            Stream::Inbox(_) => "inbox",
            Stream::Fleet(_) => "fleet",
        }
    }

    pub fn is_brain(&self) -> bool {
        matches!(self, Stream::Team(_) | Stream::Member(_))
    }

    pub fn is_fleet(&self) -> bool {
        matches!(self, Stream::Fleet(_))
    }
}

impl fmt::Display for Stream {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Stream::Team(s) => write!(f, "team:{s}"),
            Stream::Member(m) => write!(f, "member:{m}"),
            Stream::Inbox(m) => write!(f, "inbox:{m}"),
            Stream::Fleet(o) => write!(f, "fleet:{o}"),
        }
    }
}

impl TryFrom<String> for Stream {
    type Error = ContractError;
    fn try_from(s: String) -> Result<Self, ContractError> {
        let bad = || err(format!("not a stream: {s:?}"));
        let (kind, rest) = s.split_once(':').ok_or_else(bad)?;
        match kind {
            "team" => Ok(Stream::Team(Slug::try_from(rest.to_string())?)),
            "member" => Ok(Stream::Member(Ulid::try_from(rest.to_string())?)),
            "inbox" => Ok(Stream::Inbox(Ulid::try_from(rest.to_string())?)),
            "fleet" => Ok(Stream::Fleet(Ulid::try_from(rest.to_string())?)),
            _ => Err(bad()),
        }
    }
}

impl Serialize for Stream {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Stream {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Stream::try_from(String::deserialize(d)?).map_err(serde::de::Error::custom)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct OrgPath(String);

impl OrgPath {
    pub fn is_note(&self) -> bool {
        self.0.ends_with(".md")
    }
}

impl TryFrom<String> for OrgPath {
    type Error = ContractError;
    fn try_from(s: String) -> Result<Self, ContractError> {
        let chars = s.chars().count();
        let ok = (1..=512).contains(&chars)
            && !s.ends_with(".cyber.json")
            && !s.chars().any(|c| c == '\\' || c.is_control())
            && s.split('/')
                .all(|seg| !seg.is_empty() && seg != "." && seg != "..");
        if ok {
            Ok(OrgPath(s))
        } else {
            Err(err(format!("not a path: {s:?}")))
        }
    }
}
string_newtype!(OrgPath);

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NotePath(String);

impl TryFrom<String> for NotePath {
    type Error = ContractError;
    fn try_from(s: String) -> Result<Self, ContractError> {
        let path = OrgPath::try_from(s)?;
        if path.is_note() {
            Ok(NotePath(path.0))
        } else {
            Err(err(format!("a note path must end in .md: {:?}", path.0)))
        }
    }
}
string_newtype!(NotePath);

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FilePath(String);

impl TryFrom<String> for FilePath {
    type Error = ContractError;
    fn try_from(s: String) -> Result<Self, ContractError> {
        let path = OrgPath::try_from(s)?;
        if path.is_note() {
            Err(err(format!(
                "a file path must not end in .md: {:?}",
                path.0
            )))
        } else {
            Ok(FilePath(path.0))
        }
    }
}
string_newtype!(FilePath);

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Sha256(String);

impl TryFrom<String> for Sha256 {
    type Error = ContractError;
    fn try_from(s: String) -> Result<Self, ContractError> {
        if s.len() == 64
            && s.bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            Ok(Sha256(s))
        } else {
            Err(err(format!("not a SHA-256: {s:?}")))
        }
    }
}
string_newtype!(Sha256);

pub const MAX_COUNT: u64 = 9_007_199_254_740_991;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(transparent)]
pub struct Count(u64);

impl Count {
    pub fn new(n: u64) -> Option<Count> {
        (n <= MAX_COUNT).then_some(Count(n))
    }

    pub fn get(self) -> u64 {
        self.0
    }
}

impl<'de> Deserialize<'de> for Count {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let n = u64::deserialize(d)?;
        Count::new(n).ok_or_else(|| serde::de::Error::custom(format!("{n} is above 2^53 - 1")))
    }
}

const TIME: &[FormatItem<'static>] =
    format_description!("[year]-[month]-[day]T[hour]:[minute]:[second].[subsecond digits:3]Z");

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Time(OffsetDateTime);

impl Time {
    pub fn get(self) -> OffsetDateTime {
        self.0
    }
}

impl TryFrom<String> for Time {
    type Error = ContractError;
    fn try_from(s: String) -> Result<Self, ContractError> {
        let shape = "dddd-dd-ddTdd:dd:dd.dddZ";
        let shaped = s.len() == shape.len()
            && s.bytes().zip(shape.bytes()).all(|(b, want)| match want {
                b'd' => b.is_ascii_digit(),
                _ => b == want,
            });
        if !shaped {
            return Err(err(format!(
                "not a time like 2026-11-27T13:04:00.000Z: {s:?}"
            )));
        }
        let at = PrimitiveDateTime::parse(&s, TIME)
            .map_err(|_| err(format!("not a time like 2026-11-27T13:04:00.000Z: {s:?}")))?;
        Ok(Time(at.assume_utc()))
    }
}

impl TryFrom<OffsetDateTime> for Time {
    type Error = ContractError;
    fn try_from(at: OffsetDateTime) -> Result<Self, ContractError> {
        let utc = at
            .checked_to_offset(time::UtcOffset::UTC)
            .filter(|t| (0..=9999).contains(&t.year()))
            .ok_or_else(|| err(format!("a time outside the years 0 to 9999: {at}")))?;
        let ms = utc.nanosecond() / 1_000_000 * 1_000_000;
        let utc = utc.replace_nanosecond(ms).map_err(|e| err(e.to_string()))?;
        Ok(Time(utc))
    }
}

impl Serialize for Time {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let text = self.0.format(TIME).map_err(serde::ser::Error::custom)?;
        s.serialize_str(&text)
    }
}

impl<'de> Deserialize<'de> for Time {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Time::try_from(String::deserialize(d)?).map_err(serde::de::Error::custom)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Repo(pub(crate) String);

impl TryFrom<String> for Repo {
    type Error = ContractError;
    fn try_from(s: String) -> Result<Self, ContractError> {
        let ok = s.chars().count() <= 300
            && s.split_once('/')
                .is_some_and(|(host, path)| !host.is_empty() && !path.is_empty())
            && !s.ends_with(".git")
            && !s.contains(|c: char| {
                is_space(c) || c.is_uppercase() || matches!(c, '?' | '#' | '\\')
            })
            && !s.split('/').any(str::is_empty);
        if ok {
            Ok(Repo(s))
        } else {
            Err(err(format!("not a normalised repository address: {s:?}")))
        }
    }
}
string_newtype!(Repo);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Via {
    Cli,
    App,
    HubPage,
    Hub,
    Mcp(McpName),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct McpName(String);

impl TryFrom<String> for McpName {
    type Error = ContractError;
    fn try_from(s: String) -> Result<Self, ContractError> {
        if (1..=40).contains(&s.len())
            && s.bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        {
            Ok(McpName(s))
        } else {
            Err(err(format!("not an MCP client name: {s:?}")))
        }
    }
}
string_newtype!(McpName);

impl fmt::Display for Via {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Via::Cli => f.write_str("cli"),
            Via::App => f.write_str("app"),
            Via::HubPage => f.write_str("hub-page"),
            Via::Hub => f.write_str("hub"),
            Via::Mcp(name) => write!(f, "mcp:{name}"),
        }
    }
}

impl TryFrom<String> for Via {
    type Error = ContractError;
    fn try_from(s: String) -> Result<Self, ContractError> {
        match s.as_str() {
            "cli" => Ok(Via::Cli),
            "app" => Ok(Via::App),
            "hub-page" => Ok(Via::HubPage),
            "hub" => Ok(Via::Hub),
            _ => s
                .strip_prefix("mcp:")
                .and_then(|name| McpName::try_from(name.to_string()).ok())
                .map(Via::Mcp)
                .ok_or_else(|| err(format!("not a via: {s:?}"))),
        }
    }
}

impl Serialize for Via {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Via {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Via::try_from(String::deserialize(d)?).map_err(serde::de::Error::custom)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DraftedBy {
    Person,
    Agent,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContentType(String);

impl TryFrom<String> for ContentType {
    type Error = ContractError;
    fn try_from(s: String) -> Result<Self, ContractError> {
        let token = |t: &str| {
            !t.is_empty()
                && t.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"!#$&-^_.+".contains(&b))
        };
        let ok = s.len() <= 127 && s.split_once('/').is_some_and(|(a, b)| token(a) && token(b));
        if ok {
            Ok(ContentType(s))
        } else {
            Err(err(format!("not a media type: {s:?}")))
        }
    }
}
string_newtype!(ContentType);

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Text<const MIN: usize, const MAX: usize>(String);

impl<const MIN: usize, const MAX: usize> Text<MIN, MAX> {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl<const MIN: usize, const MAX: usize> TryFrom<String> for Text<MIN, MAX> {
    type Error = ContractError;
    fn try_from(s: String) -> Result<Self, ContractError> {
        let n = s.chars().count();
        if (MIN..=MAX).contains(&n) {
            Ok(Text(s))
        } else {
            Err(err(format!("{n} characters; {MIN} to {MAX} allowed")))
        }
    }
}

impl<const MIN: usize, const MAX: usize> Serialize for Text<MIN, MAX> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.0)
    }
}

impl<'de, const MIN: usize, const MAX: usize> Deserialize<'de> for Text<MIN, MAX> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Text::try_from(String::deserialize(d)?).map_err(serde::de::Error::custom)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpsUrl(String);

impl TryFrom<String> for HttpsUrl {
    type Error = ContractError;
    fn try_from(s: String) -> Result<Self, ContractError> {
        let ok = s.chars().count() <= 2048
            && s.strip_prefix("https://")
                .is_some_and(|rest| !rest.is_empty())
            && !s.contains(is_space);
        if ok {
            Ok(HttpsUrl(s))
        } else {
            Err(err(format!("not an https URL: {s:?}")))
        }
    }
}
string_newtype!(HttpsUrl);

pub(crate) fn is_space(c: char) -> bool {
    c.is_whitespace() || c == '\u{feff}'
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Version(String);

fn is_version(s: &str) -> bool {
    let (core, extra) = match s.find(['-', '+']) {
        Some(i) => (&s[..i], Some(&s[i + 1..])),
        None => (s, None),
    };
    let parts: Vec<&str> = core.split('.').collect();
    s.len() <= 60
        && parts.len() == 3
        && parts
            .iter()
            .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
        && extra.is_none_or(|e| {
            !e.is_empty()
                && e.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
        })
}

impl TryFrom<String> for Version {
    type Error = ContractError;
    fn try_from(s: String) -> Result<Self, ContractError> {
        if is_version(&s) {
            Ok(Version(s))
        } else {
            Err(err(format!("not a version: {s:?}")))
        }
    }
}
string_newtype!(Version);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CyberVersion(String);

impl TryFrom<String> for CyberVersion {
    type Error = ContractError;
    fn try_from(s: String) -> Result<Self, ContractError> {
        if is_version(s.strip_prefix("hub-").unwrap_or(&s)) {
            Ok(CyberVersion(s))
        } else {
            Err(err(format!("not a version: {s:?}")))
        }
    }
}
string_newtype!(CyberVersion);

pub(crate) fn nullable<'de, D, T>(d: D) -> Result<Option<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(d)
}

pub(crate) fn present<'de, D, T>(d: D) -> Result<Option<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    T::deserialize(d).map(Some)
}
