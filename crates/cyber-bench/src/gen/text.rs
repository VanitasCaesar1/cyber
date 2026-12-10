//! Words and the text built from them: Zipfian prose and code vocabularies,
//! and the unique tokens (hex, uuid, paths) that make a full-text
//! dictionary grow the way tool output makes it grow. The vocabularies
//! depend on the generator version only, never on the seed.

use super::rng::{mix, Rng};

const COMMON: &[&str] = &[
    "the", "of", "and", "to", "a", "in", "is", "it", "you", "that", "was", "for", "on", "are",
    "with", "as", "this", "be", "at", "have", "from", "or", "by", "not", "but", "what", "all",
    "were", "when", "we", "there", "can", "an", "your", "which", "their", "if", "do", "will",
    "each", "about", "how", "up", "out", "them", "then", "she", "many", "some", "so", "these",
    "would", "other", "into", "has", "more", "her", "two", "like", "him", "see", "time", "could",
    "no", "make", "than", "first", "been", "its", "who", "now", "people", "my", "made", "over",
    "did", "down", "only", "way", "find", "use", "may", "water", "long", "little", "very", "after",
    "words", "called", "just", "where", "most", "know", "get", "through", "back", "much", "before",
    "go", "good", "new", "write", "our", "me", "man", "too", "any", "day",
];

const SYLLABLES: &[&str] = &[
    "ka", "lo", "mi", "ra", "ten", "vor", "sil", "dan", "qui", "bel", "nor", "fa", "gru", "hel",
    "jun", "pe", "sto", "wex", "yar", "zu", "an", "or", "el", "in", "un", "ver", "tra", "pro",
    "con", "dis",
];

const CODE_PARTS: &[&str] = &[
    "get", "set", "parse", "handle", "retry", "config", "session", "index", "query", "token",
    "buffer", "cache", "file", "path", "error", "result", "value", "node", "list", "map", "build",
    "load", "store", "render", "fetch", "send", "read", "write", "check", "update", "state",
    "event", "queue", "batch", "frame", "stream", "route", "model", "field", "child",
];

const NAMES: &[&str] = &[
    "billing", "gateway", "sender", "ledger", "planner", "router", "worker", "exporter", "scanner",
    "mailer", "catalog", "checkout", "uploader", "tracker", "indexer", "resolver",
];

const EXTS: &[&str] = &[
    "rs", "ts", "py", "go", "tsx", "md", "toml", "json", "sql", "swift",
];

/// A word list sampled by rank with weight 1/rank, in integers.
struct Zipf {
    words: Vec<String>,
    cum: Vec<u64>,
}

impl Zipf {
    fn new(words: Vec<String>) -> Zipf {
        let mut total = 0u64;
        let cum = (0..words.len())
            .map(|r| {
                total += 1_000_000_000 / (r as u64 + 1);
                total
            })
            .collect();
        Zipf { words, cum }
    }

    fn sample(&self, rng: &mut Rng) -> &str {
        let t = rng.below(*self.cum.last().unwrap_or(&1));
        &self.words[self.cum.partition_point(|&c| c <= t)]
    }
}

fn pseudo(i: u64, salt: u64) -> String {
    let mut h = mix(i ^ salt);
    let syllables = 2 + h % 3;
    let mut word = String::new();
    for _ in 0..syllables {
        h = mix(h);
        word.push_str(SYLLABLES[(h % SYLLABLES.len() as u64) as usize]);
    }
    word
}

pub struct Vocab {
    prose: Zipf,
    code: Zipf,
}

impl Vocab {
    pub fn new() -> Vocab {
        let mut prose: Vec<String> = COMMON.iter().map(|w| (*w).to_owned()).collect();
        prose.extend((0..4_000).map(|i| pseudo(i, 0xA11CE)));
        let code = (0..3_000u64)
            .map(|i| {
                let h = mix(i ^ 0xC0DE);
                let part = CODE_PARTS[(h % CODE_PARTS.len() as u64) as usize];
                let tail = if h >> 8 & 1 == 0 {
                    pseudo(i, 0xB0B)
                } else {
                    CODE_PARTS[(h >> 16) as usize % CODE_PARTS.len()].to_owned()
                };
                match h >> 24 & 3 {
                    0 => format!("{part}{}{}", tail[..1].to_uppercase(), &tail[1..]),
                    _ => format!("{part}_{tail}"),
                }
            })
            .collect();
        Vocab {
            prose: Zipf::new(prose),
            code: Zipf::new(code),
        }
    }
}

impl Default for Vocab {
    fn default() -> Self {
        Vocab::new()
    }
}

/// `digits` lowercase hex digits.
pub fn hex(rng: &mut Rng, digits: usize) -> String {
    const D: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(digits);
    let mut bits = 0u64;
    for i in 0..digits {
        if i % 16 == 0 {
            bits = rng.next_u64();
        }
        out.push(D[(bits & 15) as usize] as char);
        bits >>= 4;
    }
    out
}

/// A version 4 shaped UUID.
pub fn uuid(rng: &mut Rng) -> String {
    let h = hex(rng, 32);
    format!(
        "{}-{}-4{}-8{}-{}",
        &h[..8],
        &h[8..12],
        &h[13..16],
        &h[17..20],
        &h[20..32]
    )
}

/// A random-text builder over a vocabulary and a stream.
pub struct Text<'a> {
    pub rng: &'a mut Rng,
    pub vocab: &'a Vocab,
}

impl Text<'_> {
    pub fn word(&mut self) -> &str {
        self.vocab.prose.sample(self.rng)
    }

    pub fn ident(&mut self) -> &str {
        self.vocab.code.sample(self.rng)
    }

    pub fn hex(&mut self, digits: usize) -> String {
        hex(self.rng, digits)
    }

    pub fn uuid(&mut self) -> String {
        uuid(self.rng)
    }

    /// A source path under `/work/synthetic/<project>`, with a name drawn
    /// from a wide space so most paths are new to the index.
    pub fn path(&mut self, project: &str) -> String {
        let dir = self.ident().to_owned();
        let name = self.ident().to_owned();
        let area = *self.rng.pick(NAMES);
        let ext = *self.rng.pick(EXTS);
        let n = self.rng.below(900);
        format!("/work/synthetic/{project}/{area}/{dir}/{name}_{n}.{ext}")
    }

    /// One sentence of prose.
    pub fn sentence(&mut self, out: &mut String) {
        let n = 5 + self.rng.below(12);
        for i in 0..n {
            let w = self.word().to_owned();
            if i == 0 {
                let mut cs = w.chars();
                if let Some(c) = cs.next() {
                    out.extend(c.to_uppercase());
                    out.push_str(cs.as_str());
                }
            } else {
                out.push(' ');
                out.push_str(&w);
            }
            if i > 2 && self.rng.chance(1, 12) {
                out.push(',');
            }
            if self.rng.chance(1, 30) {
                out.push_str(" `");
                out.push_str(self.ident());
                out.push('`');
            }
        }
        out.push_str(". ");
    }

    /// Prose of about `len` bytes.
    pub fn prose(&mut self, len: usize) -> String {
        let mut out = String::with_capacity(len + 64);
        while out.len() < len {
            self.sentence(&mut out);
            if self.rng.chance(1, 6) {
                out.push_str("\n\n");
            }
        }
        out.truncate(out.trim_end().len());
        out
    }

    /// One line of code.
    pub fn code_line(&mut self, out: &mut String) {
        let indent = "    ".repeat(self.rng.below(4) as usize);
        out.push_str(&indent);
        let (a, b, c) = (
            self.ident().to_owned(),
            self.ident().to_owned(),
            self.ident().to_owned(),
        );
        match self.rng.below(7) {
            0 => out.push_str(&format!("fn {a}({b}: &str) -> Result<{c}> {{")),
            1 => out.push_str(&format!("let {a} = {b}({c}, {});", self.rng.below(5000))),
            2 => {
                let h = self.hex(12);
                out.push_str(&format!("{a}.{b}(\"{h}\")?;"));
            }
            3 => out.push_str(&format!("if {a}.is_empty() {{ return {b}({c}); }}")),
            4 => out.push_str(&format!("// {a} {b} {}", self.word().to_owned())),
            5 => out.push_str(&format!(
                "const {}: u32 = {};",
                a.to_uppercase(),
                self.rng.below(100_000)
            )),
            _ => out.push('}'),
        }
        out.push('\n');
    }

    /// Code of about `len` bytes, optionally with line numbers as a file
    /// viewer prints them.
    pub fn code(&mut self, len: usize, numbered: bool) -> String {
        let mut out = String::with_capacity(len + 80);
        let mut line = 1 + self.rng.below(200);
        while out.len() < len {
            if numbered {
                out.push_str(&format!("{line:>6}\u{2192}"));
                line += 1;
            }
            self.code_line(&mut out);
        }
        out
    }

    /// `path:line:code` lines, as a search prints them.
    pub fn grep_lines(&mut self, len: usize, project: &str) -> String {
        let mut out = String::with_capacity(len + 80);
        while out.len() < len {
            let p = self.path(project);
            let n = 1 + self.rng.below(2000);
            out.push_str(&format!("{p}:{n}:"));
            self.code_line(&mut out);
        }
        out
    }

    /// Timestamped log lines carrying request ids.
    pub fn log_lines(&mut self, len: usize) -> String {
        let mut out = String::with_capacity(len + 80);
        let mut sec = self.rng.below(86_000);
        while out.len() < len {
            sec += self.rng.below(3);
            let level = *self
                .rng
                .pick(&["INFO", "INFO", "INFO", "WARN", "DEBUG", "ERROR"]);
            let id = self.uuid();
            let n = 30 + self.rng.below(60) as usize;
            let msg = self.prose(n);
            out.push_str(&format!(
                "{:02}:{:02}:{:02} {level} req={id} {msg}\n",
                sec / 3600 % 24,
                sec / 60 % 60,
                sec % 60
            ));
        }
        out
    }

    /// A test run's output; `failing` adds a failure with an exit code.
    pub fn test_output(&mut self, len: usize, failing: bool) -> String {
        let mut out = String::with_capacity(len + 200);
        while out.len() < len {
            let name = self.ident().to_owned();
            let area = self.ident().to_owned();
            out.push_str(&format!("test {area}::{name} ... ok\n"));
        }
        if failing {
            let name = self.ident().to_owned();
            let h = self.hex(16);
            out.push_str(&format!(
                "test {name} ... FAILED\n\nfailures:\n    {name}\n\n---- {name} stdout ----\nassertion failed: left == right at {h}\n\ntest result: FAILED. 1 failed\nerror: test failed, to rerun pass `--lib`\n"
            ));
        }
        out
    }

    /// A unified diff of about `len` bytes.
    pub fn diff(&mut self, len: usize, project: &str) -> String {
        let p = self.path(project);
        let mut out = format!(
            "--- a{p}\n+++ b{p}\n@@ -{0},6 +{0},7 @@\n",
            1 + self.rng.below(300)
        );
        while out.len() < len {
            let sign = *self.rng.pick(&["+", "-", " ", " "]);
            out.push_str(sign);
            self.code_line(&mut out);
        }
        out
    }

    /// A user's correction of the agent.
    pub fn correction(&mut self, project: &str) -> String {
        let a = self.ident().to_owned();
        let b = self.ident().to_owned();
        let p = self.path(project);
        match self.rng.below(6) {
            0 => format!("No, that is wrong. Don't use {a} here, use {b} instead."),
            1 => format!("Actually stop. Revert the change to {p} and do not touch {a} again."),
            2 => format!(
                "That still fails with the same error. You forgot {a}, which is why {b} breaks."
            ),
            3 => format!("Wrong file. I meant {p}, not the one you edited."),
            4 => format!("Don't add a new dependency for this. Always prefer {a} over {b}."),
            _ => format!("Undo that, it broke {a}. Never rewrite {b} without asking me first."),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn common_words_dominate_and_the_tail_is_long() {
        let vocab = Vocab::new();
        let mut rng = Rng::stream(3, 0, 0);
        let mut t = Text {
            rng: &mut rng,
            vocab: &vocab,
        };
        let mut the = 0;
        let mut distinct = std::collections::HashSet::new();
        for _ in 0..20_000 {
            let w = t.word().to_owned();
            if w == "the" {
                the += 1;
            }
            distinct.insert(w);
        }
        assert!(the > 800, "rank one is common: {the}");
        assert!(
            distinct.len() > 1_500,
            "and the tail is long: {}",
            distinct.len()
        );
    }
}
