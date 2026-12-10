//! A frozen copy of redaction, and the guard that holds the live code to it.
//!
//! Redaction's contract is byte-identical output: what reaches the index and
//! which matches are counted must not move with an optimisation. The unit
//! tests in `redact.rs` cover one line per expression; this module checks the
//! same contract over a few hundred kilobytes (about five megabytes with
//! `--ignored`) of synthetic text.
//!
//! * `reference_*` below is a verbatim copy of `redact_counted` and everything
//!   it uses (the pattern table, the UUID expression, the example list and the
//!   two helpers), taken from the 0.8.6 source. It shares nothing with
//!   `redact.rs`, so a change to a marker, to a pattern or to the order of the
//!   table changes only the live side, and the per-chunk comparison fails and
//!   names the first byte that differs. Only the names are changed.
//! * The corpus is generated here, from [`SplitMix64`] at a fixed seed.
//!   [`CORPUS_VERSION`] names the generator: any change to it moves the
//!   digests, so bump the version with it.
//! * Each corpus size has a pinned SHA-256 of the concatenated reference
//!   output and hits. It catches an edit to the reference itself, which the
//!   comparison cannot. It also moves when a dependency bump (`regex`,
//!   `regex-syntax`) changes a Unicode table or case folding, because both
//!   sides share the crate and only the digest can see that; that is a change
//!   to redaction output too, and gets the same treatment as a rule change.
//!
//! **An intended rule change** (a new kind, a different expression, another
//! order) is a design change: it needs a design doc under `docs/designs/`, and
//! the same pull request must edit `reference_*` to the new rules and replace
//! both digests, with the doc linked in the description. A speed-up leaves
//! this file alone; if it needs an edit here, it is not a speed-up.

use std::borrow::Cow;
use std::fmt::Write as _;
use std::sync::LazyLock;

use regex::{Captures, Regex};

use crate::redact::{redact_counted, Hit};
use crate::util::{hex, sha256};

// ---------------------------------------------------------------------------
// The frozen reference. Do not edit except as the module comment says.
// ---------------------------------------------------------------------------

const REFERENCE_PATTERNS: [(&str, &str); 15] = [
    (
        "pem",
        r"-----BEGIN [A-Z ]*PRIVATE KEY-----[\s\S]*?-----END [A-Z ]*PRIVATE KEY-----",
    ),
    ("aws", r"AKIA[0-9A-Z]{16}"),
    ("github", r"gh[pousr]_[A-Za-z0-9]{36,}"),
    ("github", r"github_pat_[A-Za-z0-9_]{22,}"),
    ("provider", r"sk-ant-[A-Za-z0-9_-]{20,}"),
    ("provider", r"sk-[A-Za-z0-9]{20,}"),
    ("provider", r"sk_(live|test)_[A-Za-z0-9]{16,}"),
    ("provider", r"xox[abp]-[A-Za-z0-9-]{10,}"),
    ("provider", r"AIza[A-Za-z0-9_-]{35}"),
    (
        "jwt",
        r"eyJ[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]{8,}",
    ),
    ("auth", r"(?i)authorization:\s*\S+\s+\S+"),
    (
        "kv",
        r#"(?i)\\?["']?\b[\w.-]*(secret|token|password|passwd|api_key|apikey)[\w.-]*\\?["']?\s*[=:]\s*\\?["']?([A-Za-z0-9+/=_-]{16,})\\?["']?"#,
    ),
    ("email", r"[\w.+-]+@[\w-]+(?:\.[\w-]+)*\.[A-Za-z]{2,}\b"),
    ("aadhaar", r"\b[2-9]\d{3}[\s-]?\d{4}[\s-]?\d{4}\b"),
    ("phone", r"(?:\+91[\s-]?)?\b[6-9]\d{9}\b"),
];

struct ReferencePattern {
    kind: &'static str,
    marker: String,
    regex: Regex,
}

static REFERENCE_UUID: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}\b")
        .expect("the UUID pattern is valid")
});

static REFERENCE_COMPILED: LazyLock<Vec<ReferencePattern>> = LazyLock::new(|| {
    REFERENCE_PATTERNS
        .iter()
        .map(|&(kind, pattern)| ReferencePattern {
            kind,
            marker: format!("[redacted:{kind}]"),
            regex: Regex::new(pattern).expect("the redaction patterns are valid"),
        })
        .collect()
});

static REFERENCE_EXAMPLES: LazyLock<Vec<String>> = LazyLock::new(|| {
    vec![
        ["AKIA", "IOSFODNN7EXAMPLE"].concat(),
        ["ghp_", "16C7e42F292c6912E7710c838347Ae178B4a"].concat(),
        ["eyJzdWIiOiIxMjM0NTY3ODkw", "IiwibmFtZSI6IkpvaG4gRG9lIi"].concat(),
    ]
});

fn reference_is_example(kind: &str, matched: &str) -> bool {
    let lower = matched.to_ascii_lowercase();
    if lower.contains("example") || lower.contains("xxxxxxxx") || lower.contains("00000000") {
        return true;
    }
    if kind == "provider" && matched.starts_with("sk_test_") {
        return true;
    }
    REFERENCE_EXAMPLES
        .iter()
        .any(|e| matched.contains(e.as_str()))
}

fn reference_redact_counted(raw: &str) -> (String, Vec<Hit>) {
    reference_redact_gated(raw, |_| true)
}

/// The reference loop with a gate that may skip a pattern. The reference
/// itself never skips (`|_| true`); the tests use a gate that looks at the
/// raw text to show the corpus catches a prefilter that does.
fn reference_redact_gated(raw: &str, gate: impl Fn(&Regex) -> bool) -> (String, Vec<Hit>) {
    let mut text = raw.to_owned();
    let mut hits: Vec<Hit> = Vec::new();
    for pattern in REFERENCE_COMPILED.iter() {
        if !gate(&pattern.regex) {
            continue;
        }
        let kind = pattern.kind;
        let mut found: Vec<Hit> = Vec::new();
        let replaced = if pattern.kind == "kv" {
            pattern.regex.replace_all(&text, |captures: &Captures| {
                if reference_secret_shaped(&captures[2]) {
                    found.push(Hit {
                        kind,
                        example: reference_is_example(kind, &captures[2]),
                    });
                    pattern.marker.clone()
                } else {
                    captures[0].to_owned()
                }
            })
        } else if matches!(pattern.kind, "aadhaar" | "phone") {
            let uuids: Vec<(usize, usize)> = REFERENCE_UUID
                .find_iter(&text)
                .map(|m| (m.start(), m.end()))
                .collect();
            let inside = |s: usize, e: usize| uuids.iter().any(|&(a, b)| a <= s && e <= b);
            pattern.regex.replace_all(&text, |captures: &Captures| {
                let m = captures.get(0).expect("group 0 is the match");
                if inside(m.start(), m.end()) {
                    m.as_str().to_owned()
                } else {
                    found.push(Hit {
                        kind,
                        example: false,
                    });
                    pattern.marker.clone()
                }
            })
        } else {
            pattern.regex.replace_all(&text, |captures: &Captures| {
                found.push(Hit {
                    kind,
                    example: reference_is_example(kind, &captures[0]),
                });
                pattern.marker.clone()
            })
        };
        if let Cow::Owned(changed) = replaced {
            text = changed;
        }
        hits.extend(found);
    }
    (text, hits)
}

fn reference_secret_shaped(value: &str) -> bool {
    value.bytes().any(|b| b.is_ascii_alphabetic()) && value.bytes().any(|b| b.is_ascii_digit())
}

// ---------------------------------------------------------------------------
// The corpus.
// ---------------------------------------------------------------------------

/// The generator's version. Changing anything in the corpus code below moves
/// the digests: bump this with the digests.
const CORPUS_VERSION: u32 = 1;

/// The generator's seed, fixed.
const CORPUS_SEED: u64 = 0x4849_5050_4f5f_5231;

/// The always-on corpus: at least 300 KB (a tool-output chunk overshoots).
const SMALL_BYTES: usize = 300_000;

/// The large corpus, run with `--ignored`: about 5 MB.
const LARGE_BYTES: usize = 5_000_000;

/// SHA-256 of the reference's output and hits over the small corpus.
const SMALL_DIGEST: &str = "c902a2f1eb1e257cbb502bbc193394b80817c287b3ecbc65db98a49528c9a4a8";

/// SHA-256 of the reference's output and hits over the large corpus.
const LARGE_DIGEST: &str = "c16fd14cf237bb2a483eb62c29fe9e0d0380c64f5fe980745c2ea135602ab338";

const LEAKS: &str = include_str!("../../../fixtures/redaction/leaks.txt");
const CODE: &str = include_str!("../../../fixtures/redaction/code.txt");
const EXPECTED: &str = include_str!("../../../fixtures/redaction/expected.txt");

const DIGITS: &str = "0123456789";
const ALNUM: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
const UPPER_DIGIT: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
const URL_SAFE: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789_-";
const HEX_LOWER: &str = "0123456789abcdef";
const LETTERS: &str = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ";
const VALUE_CHARS: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/=_-";

const WORDS: [&str; 40] = [
    "the", "build", "failed", "after", "we", "moved", "the", "cache", "into", "a", "separate",
    "step", "and", "then", "retried", "twice", "because", "network", "was", "flaky", "please",
    "check", "logs", "for", "session", "turn", "tool", "result", "deploy", "branch", "review",
    "merge", "notes", "index", "schema", "query", "latency", "token", "secret", "password",
];

/// Words that are not ASCII. `\u{17f}` (long s) and `\u{212a}` (Kelvin sign)
/// fold to `s` and `k` under `(?i)`, so they reach the case-insensitive
/// expressions.
const UNICODE_WORDS: [&str; 16] = [
    "naïve",
    "café",
    "Zürich",
    "日本語のテキスト",
    "Привет",
    "संदेश",
    "مرحبا",
    "🦛",
    "e\u{301}",
    "\u{17f}ecret",
    "to\u{212a}en",
    "pa\u{17f}\u{17f}word",
    "\u{212a}elvin",
    "ǅ",
    "İstanbul",
    "ﬁne",
];

struct SplitMix64(u64);

impl SplitMix64 {
    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// A number below `n`, which is not zero.
    fn below(&mut self, n: usize) -> usize {
        usize::try_from(self.next_u64() % n as u64).expect("below n fits usize")
    }

    /// A number in `lo..=hi`.
    fn range(&mut self, lo: usize, hi: usize) -> usize {
        lo + self.below(hi - lo + 1)
    }

    fn one_in(&mut self, n: usize) -> bool {
        self.below(n) == 0
    }

    fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len())]
    }
}

/// `lo..=hi` characters drawn from `alphabet` (ASCII).
fn from_alphabet(rng: &mut SplitMix64, alphabet: &str, lo: usize, hi: usize) -> String {
    let chars = alphabet.as_bytes();
    (0..rng.range(lo, hi))
        .map(|_| char::from(chars[rng.below(chars.len())]))
        .collect()
}

/// Exactly `n` characters from `alphabet`.
fn exactly(rng: &mut SplitMix64, alphabet: &str, n: usize) -> String {
    from_alphabet(rng, alphabet, n, n)
}

/// A number of `n` digits whose first digit is drawn from `first`.
fn number(rng: &mut SplitMix64, first: &str, n: usize) -> String {
    let mut out = exactly(rng, first, 1);
    out.push_str(&exactly(rng, DIGITS, n - 1));
    out
}

fn uuid(rng: &mut SplitMix64) -> String {
    let alphabet = match rng.below(3) {
        0 => HEX_LOWER,
        1 => DIGITS,
        _ => "0123456789ABCDEF",
    };
    let groups = [8, 4, 4, 4, 12].map(|n| exactly(rng, alphabet, n));
    groups.join("-")
}

fn aadhaar_digits(rng: &mut SplitMix64) -> String {
    let sep = *rng.pick(&["", " ", "-", "  "]);
    format!(
        "{}{sep}{}{sep}{}",
        number(rng, "23456789", 4),
        exactly(rng, DIGITS, 4),
        exactly(rng, DIGITS, 4)
    )
}

fn phone_digits(rng: &mut SplitMix64) -> String {
    let prefix = *rng.pick(&["", "", "+91", "+91 ", "+91-"]);
    format!("{prefix}{}", number(rng, "6789", 10))
}

fn kv_line(rng: &mut SplitMix64) -> String {
    let key = *rng.pick(&[
        "secret",
        "token",
        "password",
        "passwd",
        "api_key",
        "apikey",
        "DB_PASSWORD",
        "my.api-token",
        "clientSecret",
        "SESSION_TOKEN",
        "to\u{212a}en",
        "\u{17f}ecret",
        "pa\u{17f}\u{17f}word",
        "api_\u{212a}ey",
        "tokens",
        "token_count",
        "password_hint",
    ]);
    let sep = *rng.pick(&["=", ":", " = ", ": ", " :", "=\t"]);
    let (open, close) = *rng.pick(&[
        ("", ""),
        ("\"", "\""),
        ("'", "'"),
        ("\\\"", "\\\""),
        ("\"", ""),
    ]);
    let (key_open, key_close) = *rng.pick(&[("", ""), ("\"", "\""), ("'", "'"), ("\\\"", "\\\"")]);
    let value = match rng.below(6) {
        0 => from_alphabet(rng, LETTERS, 16, 40),
        1 => from_alphabet(rng, DIGITS, 16, 40),
        2 => from_alphabet(rng, VALUE_CHARS, 16, 48),
        3 => from_alphabet(rng, ALNUM, 8, 15),
        4 => format!(
            "{}EXAMPLE{}",
            exactly(rng, LETTERS, 8),
            exactly(rng, DIGITS, 8)
        ),
        _ => format!("{}{}", exactly(rng, LETTERS, 10), exactly(rng, DIGITS, 10)),
    };
    format!("{key_open}{key}{key_close}{sep}{open}{value}{close}")
}

fn email(rng: &mut SplitMix64) -> String {
    match rng.below(8) {
        0 => "sam@example.com".to_owned(),
        1 => format!(
            "{}.{}+{}@mail.{}.co.uk",
            exactly(rng, "abcdefgh", 4),
            exactly(rng, "ijklmnop", 4),
            exactly(rng, "qrstuv", 3),
            exactly(rng, "abcdef", 5)
        ),
        2 => "react@18.3.1".to_owned(),
        3 => "@types/node@20.10.5".to_owned(),
        4 => "@scope/pkg@1.2.3".to_owned(),
        5 => "ünï.cödé@bücher.example.de".to_owned(),
        6 => format!("{}@host", exactly(rng, "abcdef", 6)),
        _ => format!(
            "{}@{}.{}",
            exactly(rng, "abcdefgh", 6),
            exactly(rng, "abcdefgh", 6),
            *rng.pick(&["com", "io", "org", "c", "x1"])
        ),
    }
}

/// One redactable or near-miss shape, as a span of text.
fn shape(rng: &mut SplitMix64) -> String {
    match rng.below(40) {
        0 => {
            let kind = *rng.pick(&["RSA ", "EC ", "OPENSSH ", ""]);
            let body = from_alphabet(rng, ALNUM, 40, 400);
            format!("-----BEGIN {kind}PRIVATE KEY-----\n{body}\n-----END {kind}PRIVATE KEY-----")
        }
        // An unterminated key, which stays.
        1 => format!(
            "-----BEGIN PRIVATE KEY-----\n{}",
            from_alphabet(rng, ALNUM, 20, 80)
        ),
        2 => format!("AKIA{}", exactly(rng, UPPER_DIGIT, 16)),
        3 => ["AKIA", "IOSFODNN7EXAMPLE"].concat(),
        4 => format!(
            "gh{}_{}",
            rng.pick(&['p', 'o', 'u', 's', 'r']),
            from_alphabet(rng, ALNUM, 35, 60)
        ),
        5 => format!(
            "github_pat_{}",
            from_alphabet(rng, &format!("{ALNUM}_"), 20, 82)
        ),
        6 => format!("sk-ant-{}", from_alphabet(rng, URL_SAFE, 18, 40)),
        7 => format!("sk-{}", from_alphabet(rng, ALNUM, 18, 48)),
        8 => format!(
            "sk_{}_{}",
            rng.pick(&["live", "test"]),
            from_alphabet(rng, ALNUM, 14, 32)
        ),
        9 => format!(
            "xox{}-{}",
            rng.pick(&['a', 'b', 'p', 'c']),
            from_alphabet(rng, &format!("{ALNUM}-"), 8, 40)
        ),
        10 => format!("AIza{}", from_alphabet(rng, URL_SAFE, 34, 36)),
        11 => format!(
            "eyJ{}.{}.{}",
            from_alphabet(rng, URL_SAFE, 7, 60),
            from_alphabet(rng, URL_SAFE, 7, 60),
            from_alphabet(rng, URL_SAFE, 7, 60)
        ),
        12 => format!(
            "{}{}: {} {}",
            rng.pick(&["Authorization", "authorization", "AUTHORIZATION"]),
            rng.pick(&["", " "]),
            rng.pick(&["Bearer", "Basic", "Token"]),
            from_alphabet(rng, ALNUM, 4, 40)
        ),
        13 => format!(
            "Authorization:\t{}\n{}",
            "Bearer",
            from_alphabet(rng, ALNUM, 4, 30)
        ),
        14..=16 => kv_line(rng),
        17 | 18 => email(rng),
        19 | 20 => aadhaar_digits(rng),
        21 | 22 => phone_digits(rng),
        // A UUID beside digits that look like a phone or an Aadhaar number.
        23..=26 => {
            let id = uuid(rng);
            let digits = if rng.one_in(2) {
                phone_digits(rng)
            } else {
                aadhaar_digits(rng)
            };
            match rng.below(5) {
                0 => format!("{id} {digits}"),
                1 => format!("{digits} {id}"),
                2 => format!("{id}-{digits}"),
                3 => format!("id={id}, phone={digits}"),
                _ => format!("{digits}/{id}/{digits}"),
            }
        }
        // A UUID whose groups are digits only, which an Aadhaar match could
        // otherwise cut out of.
        27 => format!(
            "{}-{}-{}-{}-{}",
            exactly(rng, DIGITS, 8),
            number(rng, "23456789", 4),
            number(rng, "23456789", 4),
            exactly(rng, DIGITS, 4),
            exactly(rng, DIGITS, 12)
        ),
        // Numbers that are near misses.
        28 => number(rng, "012345", 10),
        29 => format!("{} {}", number(rng, "1", 4), exactly(rng, DIGITS, 8)),
        // Every shape in the fixtures, verbatim.
        30 => {
            let lines: Vec<&str> = LEAKS.lines().collect();
            let line = *rng.pick(&lines);
            line.split_once(' ')
                .map_or(line, |(_, rest)| rest)
                .to_owned()
        }
        31 => {
            let lines: Vec<&str> = CODE.lines().collect();
            (*rng.pick(&lines)).to_owned()
        }
        // Shapes glued to what follows with no separator. One pass's marker
        // puts a word boundary where there was none, so a later pass matches
        // text it could not match on the raw input. A prefilter that decides
        // from the raw text would skip that pass.
        32 => format!(
            "AKIA{}{}",
            exactly(rng, UPPER_DIGIT, 16),
            number(rng, "6789", 10)
        ),
        33 => format!(
            "AKIA{}{}",
            exactly(rng, UPPER_DIGIT, 16),
            aadhaar_digits(rng)
        ),
        34 => format!(
            "AIza{}{}",
            exactly(rng, URL_SAFE, 35),
            number(rng, "6789", 10)
        ),
        35 => format!("{}\"{}", kv_line(rng), email(rng)),
        // The documentation tokens `is_example` lists, built from pieces.
        36 => ["ghp_", "16C7e42F292c6912E7710c838347Ae178B4a"].concat(),
        37 => format!(
            "{}.{}.{}",
            ["eyJzdWIiOiIxMjM0NTY3ODkw", "IiwibmFtZSI6IkpvaG4gRG9lIi"].concat(),
            exactly(rng, URL_SAFE, 10),
            exactly(rng, URL_SAFE, 10)
        ),
        // Placeholders: eight x's or eight zeros, and no word `example`.
        38 => {
            if rng.one_in(2) {
                format!("sk-{}", "x".repeat(24))
            } else {
                format!("AKIA{}{}", "0".repeat(8), exactly(rng, UPPER_DIGIT, 8))
            }
        }
        _ => format!("sk_test_{}", from_alphabet(rng, ALNUM, 16, 28)),
    }
}

fn word(rng: &mut SplitMix64, unicode: bool) -> &'static str {
    if unicode && rng.one_in(3) {
        UNICODE_WORDS[rng.below(UNICODE_WORDS.len())]
    } else {
        WORDS[rng.below(WORDS.len())]
    }
}

fn prose(rng: &mut SplitMix64, unicode: bool) -> String {
    let mut out = String::new();
    for _ in 0..rng.range(1, 6) {
        for i in 0..rng.range(6, 30) {
            if i > 0 {
                out.push(' ');
            }
            out.push_str(word(rng, unicode));
            if rng.one_in(14) {
                out.push(' ');
                out.push_str(&shape(rng));
            }
        }
        out.push_str(".\n");
    }
    out
}

fn code(rng: &mut SplitMix64) -> String {
    let mut out = String::new();
    for _ in 0..rng.range(5, 40) {
        let name = exactly(rng, "abcdefghijklmnop", 6);
        let line = match rng.below(8) {
            0 => format!(
                "fn {name}(x: u32) -> u32 {{ x.wrapping_mul({}) }}",
                rng.below(1000)
            ),
            1 => format!(
                "const {name}: &str = \"{}\";",
                from_alphabet(rng, ALNUM, 4, 30)
            ),
            2 => format!("    let {name} = {};", number(rng, "123456789", 10)),
            3 => format!("    let {name} = headers.get(\"Authorization\");"),
            4 => format!(
                "{name}.{}({});",
                rng.pick(&["push", "len", "map"]),
                rng.below(99)
            ),
            5 => format!("    // {}", shape(rng)),
            6 => format!(
                "const {name} = process.env.{};",
                rng.pick(&["API_KEY", "TOKEN"])
            ),
            _ => format!("export {} = {};", kv_line(rng), rng.below(9)),
        };
        out.push_str(&line);
        out.push('\n');
    }
    out
}

fn env_lines(rng: &mut SplitMix64) -> String {
    let mut out = String::new();
    for _ in 0..rng.range(5, 40) {
        out.push_str(&kv_line(rng));
        out.push('\n');
    }
    out
}

fn shapes_only(rng: &mut SplitMix64) -> String {
    let mut out = String::new();
    for _ in 0..rng.range(10, 60) {
        out.push_str(&shape(rng));
        out.push(*rng.pick(&['\n', ' ', ',', ';', '"', '\t']));
    }
    out
}

/// A tool result: 20 to 200 KB of log lines, JSON, hex dumps and number
/// tables with a shape now and then.
fn tool_output(rng: &mut SplitMix64) -> String {
    let target = rng.range(20_000, 200_000);
    let mut out = String::with_capacity(target + 512);
    while out.len() < target {
        match rng.below(5) {
            0 => {
                let _ = writeln!(
                    out,
                    "2026-01-{:02}T03:04:05Z INFO worker-{} handled {} in {}ms",
                    rng.range(1, 28),
                    rng.below(16),
                    uuid(rng),
                    rng.below(900)
                );
            }
            1 => {
                let _ = write!(out, "{:08x}:", rng.below(1 << 24));
                for _ in 0..8 {
                    let _ = write!(out, " {}", exactly(rng, HEX_LOWER, 4));
                }
                out.push('\n');
            }
            2 => {
                let _ = writeln!(
                    out,
                    "{{\"id\":{},\"name\":\"{}\",\"tags\":[\"a\",\"b\"]}}",
                    rng.below(100_000),
                    word(rng, true)
                );
            }
            3 => {
                let _ = writeln!(
                    out,
                    "{} {} {}",
                    exactly(rng, DIGITS, 10),
                    exactly(rng, DIGITS, 12),
                    exactly(rng, DIGITS, 4)
                );
            }
            _ => {
                let _ = writeln!(out, "{}", prose(rng, true).trim_end());
            }
        }
        if rng.one_in(40) {
            out.push_str(&shape(rng));
            out.push('\n');
        }
    }
    out
}

/// The corpus as chunks, each one a turn's text, until `total` bytes.
/// Chunk 0 is every shape in the fixtures, whole, so the first comparison is
/// the fixtures themselves; the rest are drawn from the generator.
fn corpus(total: usize) -> Vec<String> {
    let mut rng = SplitMix64(CORPUS_SEED);
    let mut chunks = vec![format!("{LEAKS}{CODE}")];
    let mut size = chunks[0].len();
    let mut i = 0usize;
    while size < total {
        let chunk = if i % 23 == 7 {
            tool_output(&mut rng)
        } else {
            match rng.below(10) {
                0..=3 => prose(&mut rng, false),
                4 | 5 => code(&mut rng),
                6 => env_lines(&mut rng),
                7 => shapes_only(&mut rng),
                _ => prose(&mut rng, true),
            }
        };
        size += chunk.len();
        chunks.push(chunk);
        i += 1;
    }
    chunks
}

// ---------------------------------------------------------------------------
// The comparison.
// ---------------------------------------------------------------------------

/// The byte offset of the first difference between `a` and `b`, moved back
/// to a character boundary of both; `None` when they are equal.
fn first_difference(a: &str, b: &str) -> Option<usize> {
    if a == b {
        return None;
    }
    let mut at = a.bytes().zip(b.bytes()).take_while(|(x, y)| x == y).count();
    while !(a.is_char_boundary(at) && b.is_char_boundary(at)) {
        at -= 1;
    }
    Some(at)
}

/// `text` from `at`, a few characters, for a failure message.
fn excerpt(text: &str, at: usize) -> String {
    text[at..].chars().take(60).collect()
}

/// Redacts every chunk both ways. `Err` names the first chunk, the first
/// byte of its output, or the first hit, where the live code differs;
/// `Ok` is the reference's digest and the hits it counted.
fn compare(chunks: &[String]) -> Result<(String, Vec<Hit>), String> {
    let mut framed: Vec<u8> = Vec::new();
    let mut all_hits: Vec<Hit> = Vec::new();
    let mut consumed = 0usize;
    for (n, chunk) in chunks.iter().enumerate() {
        let (want, want_hits) = reference_redact_counted(chunk);
        let (got, got_hits) = redact_counted(chunk);
        if let Some(at) = first_difference(got.as_str(), &want) {
            return Err(format!(
                "chunk {n} (corpus byte {consumed}): output differs at byte {at}: live {:?}, reference {:?}",
                excerpt(got.as_str(), at),
                excerpt(&want, at)
            ));
        }
        if got_hits != want_hits {
            let at = got_hits
                .iter()
                .zip(&want_hits)
                .position(|(g, w)| g != w)
                .unwrap_or_else(|| got_hits.len().min(want_hits.len()));
            return Err(format!(
                "chunk {n} (corpus byte {consumed}): hits differ at hit {at}: live {:?} of {}, reference {:?} of {}",
                got_hits.get(at),
                got_hits.len(),
                want_hits.get(at),
                want_hits.len()
            ));
        }
        framed.extend_from_slice(&(want.len() as u64).to_le_bytes());
        framed.extend_from_slice(want.as_bytes());
        framed.extend_from_slice(&(want_hits.len() as u64).to_le_bytes());
        for hit in &want_hits {
            framed.extend_from_slice(&(hit.kind.len() as u64).to_le_bytes());
            framed.extend_from_slice(hit.kind.as_bytes());
            framed.push(u8::from(hit.example));
        }
        all_hits.extend(want_hits);
        consumed += chunk.len();
    }
    Ok((hex(&sha256(&framed)), all_hits))
}

/// The corpus really exercised what it is meant to: every kind matched,
/// examples and non-examples, and text that must stay was left alone.
fn assert_covers(chunks: &[String], hits: &[Hit]) {
    for kind in [
        "pem", "aws", "github", "provider", "jwt", "auth", "kv", "email", "aadhaar", "phone",
    ] {
        let live = hits.iter().filter(|h| h.kind == kind && !h.example).count();
        assert!(live >= 5, "{kind}: only {live} live hits");
    }
    for kind in ["aws", "kv", "email", "github", "jwt", "provider"] {
        assert!(
            hits.iter().any(|h| h.kind == kind && h.example),
            "{kind}: no example hit"
        );
    }
    let text: String = chunks.concat();
    // The Unicode folds, and each branch of `is_example` on its own: the
    // placeholders, the test key and the documentation tokens.
    for needle in [
        "\u{212a}",
        "\u{17f}",
        "日本語",
        "Привет",
        "sk_test_",
        "xxxxxxxx",
        "AKIA00000000",
    ] {
        assert!(text.contains(needle), "the corpus lacks {needle:?}");
    }
    // Built from pieces, so no scanner sees a token in the source.
    for needle in [
        ["ghp_", "16C7e42F292c6912E7710c838347Ae178B4a"].concat(),
        ["eyJzdWIiOiIxMjM0NTY3ODkw", "IiwibmFtZSI6IkpvaG4gRG9lIi"].concat(),
    ] {
        assert!(text.contains(&needle), "the corpus lacks {needle:?}");
    }
    // The class of bug a prefilter brings: deciding which patterns to run
    // from the raw text. The corpus must make that differ from the reference
    // on at least one chunk, or it cannot catch it.
    assert!(
        chunks.iter().any(|c| {
            reference_redact_gated(c, |re| re.is_match(c)) != reference_redact_counted(c)
        }),
        "no chunk shows a replacement making a later pattern match"
    );
    // A UUID stays whole beside redacted digits.
    assert!(
        chunks.iter().any(|c| {
            let (out, _) = reference_redact_counted(c);
            out.contains("[redacted:phone]") && REFERENCE_UUID.is_match(&out)
        }),
        "no chunk keeps a UUID beside a phone number"
    );
}

fn run(total: usize, digest: &str) {
    let chunks = corpus(total);
    let bytes: usize = chunks.iter().map(String::len).sum();
    let (got, hits) = match compare(&chunks) {
        Ok(done) => done,
        Err(why) => panic!("redaction no longer equals its reference: {why}"),
    };
    assert_covers(&chunks, &hits);
    assert_eq!(
        got, digest,
        "the reference's digest over {} chunks, {bytes} bytes, {} hits, corpus version {CORPUS_VERSION}, \
         moved: an intended rule change updates the reference and this digest with a design doc; \
         a regex or regex-syntax bump that moves it changes redaction output and needs the same",
        chunks.len(),
        hits.len()
    );
}

mod tests {
    use super::*;

    #[test]
    fn the_reference_redacts_the_fixtures_as_expected() {
        let (out, hits) = reference_redact_counted(LEAKS);
        assert_eq!(out, EXPECTED);
        assert_eq!(hits.len(), 17);
        let (code, code_hits) = reference_redact_counted(CODE);
        assert_eq!(code, CODE);
        assert!(code_hits.is_empty());
    }

    #[test]
    fn the_reference_and_live_agree_on_each_fixture_line() {
        // Line by line, so a failure names the line; the corpus tests then
        // check whole chunks.
        for line in LEAKS.lines().chain(CODE.lines()) {
            let (want, want_hits) = reference_redact_counted(line);
            let (got, got_hits) = redact_counted(line);
            assert_eq!(want, got.as_str(), "output for {line:?}");
            assert_eq!(want_hits, got_hits, "hits for {line:?}");
        }
    }

    #[test]
    fn a_gate_that_reads_the_raw_text_is_caught_by_a_glued_shape() {
        let raw = format!("AKIA{}9876543210", "A1".repeat(8));
        let (want, _) = reference_redact_counted(&raw);
        assert_eq!(want, "[redacted:aws][redacted:phone]");
        let (gated, _) = reference_redact_gated(&raw, |re| re.is_match(&raw));
        assert_eq!(gated, "[redacted:aws]9876543210");
    }

    #[test]
    fn the_first_difference_is_named_on_a_character_boundary() {
        assert_eq!(first_difference("abc", "abc"), None);
        assert_eq!(first_difference("abcd", "abXd"), Some(2));
        assert_eq!(first_difference("abc", "abcd"), Some(3));
        // "é" and "è" share their first byte.
        assert_eq!(first_difference("aé", "aè"), Some(1));
        assert_eq!(first_difference("", "x"), Some(0));
    }

    #[test]
    fn the_corpus_is_the_same_every_run_and_the_small_one_is_a_prefix() {
        let small = corpus(20_000);
        assert_eq!(small, corpus(20_000));
        let larger = corpus(60_000);
        assert_eq!(larger[..small.len() - 1], small[..small.len() - 1]);
    }

    #[test]
    fn redaction_equals_its_reference_over_the_small_corpus() {
        run(SMALL_BYTES, SMALL_DIGEST);
    }

    /// About 5 MB: `cargo test -p cyber-core redact_reference -- --ignored`,
    /// best with `--release`.
    #[test]
    #[ignore = "five megabytes; run with --ignored, preferably --release"]
    fn redaction_equals_its_reference_over_the_large_corpus() {
        run(LARGE_BYTES, LARGE_DIGEST);
    }
}
