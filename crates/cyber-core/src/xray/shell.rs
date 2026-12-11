use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;
use serde_json::Value;

use crate::dream::observed::{call, split_commands};
use crate::index::StoredTurn;
use crate::names;
use crate::rollup::is_call;
use crate::rollup::work::command_of;

pub(crate) fn pairs(turns: &[StoredTurn]) -> Vec<(usize, Option<usize>)> {
    let mut pairs: Vec<(usize, Option<usize>)> = Vec::new();
    let mut waiting: Vec<usize> = Vec::new();
    for (i, t) in turns.iter().enumerate() {
        if t.role != "tool" {
            waiting.clear();
        } else if is_call(t) {
            waiting.push(pairs.len());
            pairs.push((i, None));
        } else {
            let name = t.tool_name.as_deref();
            if let Some(w) = waiting
                .iter()
                .position(|&p| turns[pairs[p].0].tool_name.as_deref() == name)
            {
                pairs[waiting.remove(w)].1 = Some(i);
            }
        }
    }
    pairs
}

pub(crate) fn input(turn: &StoredTurn) -> Option<(&str, Value)> {
    let (name, raw) = call(turn)?;
    let v = serde_json::from_str(raw).ok()?;
    Some((name, v))
}

pub(crate) fn script(turn: &StoredTurn) -> Option<String> {
    let (name, raw) = call(turn)?;
    command_of(name, raw)
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Simple {
    pub words: Vec<String>,
    pub written: Vec<String>,
}

impl Simple {
    pub fn program(&self) -> Option<(String, Vec<&str>)> {
        let mut w: Vec<&str> = self.words.iter().map(String::as_str).collect();
        loop {
            while w.first().is_some_and(|x| is_assignment(x)) {
                w.remove(0);
            }
            let first = *w.first()?;
            let base = base(first);
            match base.as_str() {
                "command" if matches!(w.get(1).copied(), Some("-v" | "-V")) => return None,
                "env" | "time" | "nice" | "nohup" | "npx" | "bunx" | "caffeinate" | "sudo"
                | "command" | "exec" | "xargs" => {
                    w.remove(0);
                    while let Some(x) = w.first().copied() {
                        if !x.starts_with('-') {
                            break;
                        }
                        w.remove(0);
                        let takes_value = match base.as_str() {
                            "nice" => x == "-n",
                            "sudo" => matches!(x, "-u" | "-g" | "-h"),
                            "xargs" => {
                                matches!(x, "-n" | "-I" | "-L" | "-P" | "-s" | "-E" | "-d")
                            }
                            _ => false,
                        };
                        if takes_value && !w.is_empty() {
                            w.remove(0);
                        }
                    }
                }
                "timeout" | "gtimeout" => {
                    w.remove(0);
                    while w.first().is_some_and(|x| x.starts_with('-')) {
                        w.remove(0);
                    }
                    if !w.is_empty() {
                        w.remove(0);
                    }
                }
                "xcrun" => {
                    w.remove(0);
                    while let Some(x) = w.first().copied() {
                        if !x.starts_with('-') {
                            break;
                        }
                        w.remove(0);
                        if matches!(x, "--sdk" | "-sdk" | "--toolchain" | "-toolchain")
                            && !w.is_empty()
                        {
                            w.remove(0);
                        }
                    }
                }
                "lockf" | "flock" => {
                    w.remove(0);
                    while let Some(x) = w.first().copied() {
                        if !x.starts_with('-') {
                            break;
                        }
                        w.remove(0);
                        if matches!(x, "-t" | "-w" | "--timeout" | "-E" | "--conflict-exit-code")
                            && !w.is_empty()
                        {
                            w.remove(0);
                        }
                    }
                    if !w.is_empty() {
                        w.remove(0);
                    }
                }
                "uv" | "poetry" | "pipenv" if w.get(1) == Some(&"run") => {
                    w.drain(..2);
                }
                "bundle" if w.get(1) == Some(&"exec") => {
                    w.drain(..2);
                }
                "python" | "python3" if w.get(1) == Some(&"-m") && w.len() > 2 => {
                    w.drain(..2);
                }
                _ => break,
            }
        }
        let prog = base(w.first()?);
        let args: Vec<&str> = w[1..]
            .iter()
            .copied()
            .filter(|a| !(a.starts_with('+') && prog == "cargo"))
            .collect();
        Some((prog, args))
    }
}

impl Simple {
    pub fn home_assignments(&self) -> Vec<(&'static str, String)> {
        self.words
            .iter()
            .take_while(|w| is_assignment(w) || !names::is_program_path(w))
            .filter_map(|w| home_assignment(w))
            .collect()
    }

    pub fn exported_homes(&self) -> Vec<(&'static str, String)> {
        match self.words.split_first() {
            Some((first, rest)) if base(first) == "export" => {
                rest.iter().filter_map(|w| home_assignment(w)).collect()
            }
            _ => Vec::new(),
        }
    }
}

fn home_assignment(word: &str) -> Option<(&'static str, String)> {
    let (name, value) = word.split_once('=')?;
    let name = [names::HOME_VAR].into_iter().find(|v| *v == name)?;
    let value = value.trim_matches(|c| c == '"' || c == '\'');
    Some((name, value.to_owned()))
}

fn base(word: &str) -> String {
    Path::new(word)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| word.to_owned())
}

fn is_assignment(word: &str) -> bool {
    match word.split_once('=') {
        Some((name, _)) => {
            !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        }
        None => false,
    }
}

pub(crate) fn heredocs(script: &str) -> (String, Vec<String>) {
    let mut out = String::with_capacity(script.len());
    let mut bodies = Vec::new();
    let mut lines = script.lines();
    while let Some(line) = lines.next() {
        out.push_str(line);
        out.push('\n');
        let Some(delim) = heredoc_delimiter(line) else {
            continue;
        };
        let mut body = String::new();
        for l in lines.by_ref() {
            if l.trim() == delim {
                break;
            }
            body.push_str(l);
            body.push('\n');
        }
        bodies.push(body);
    }
    (out, bodies)
}

pub(crate) fn heredoc_targets(script: &str) -> Vec<(Option<String>, String)> {
    static OPENER: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r#"<<-?\s*['"]?\w+['"]?"#).expect("valid regex"));
    let mut out = Vec::new();
    let mut lines = script.lines();
    while let Some(line) = lines.next() {
        let Some(delim) = heredoc_delimiter(line) else {
            continue;
        };
        let mut body = String::new();
        for l in lines.by_ref() {
            if l.trim() == delim {
                break;
            }
            body.push_str(l);
            body.push('\n');
        }
        let opener = OPENER.replace(line, " ");
        let target = plain_commands(&opener).into_iter().find_map(|c| {
            match c.words.first().map(|w| base(w)).as_deref() {
                Some("cat") => c.written.first().cloned(),
                Some("tee") => c.words[1..].iter().find(|w| !w.starts_with('-')).cloned(),
                _ => None,
            }
        });
        out.push((target, body));
    }
    out
}

fn heredoc_delimiter(line: &str) -> Option<String> {
    let i = line.find("<<")?;
    let rest = &line[i + 2..];
    if rest.starts_with('<') {
        return None;
    }
    let rest = rest.trim_start_matches('-').trim_start();
    let word: String = rest
        .chars()
        .take_while(|c| !c.is_whitespace() && !matches!(c, ';' | '|' | '&' | ')'))
        .collect();
    let word = word.trim_matches(|c| c == '\'' || c == '"').to_owned();
    (!word.is_empty() && word.chars().all(|c| c.is_alphanumeric() || c == '_')).then_some(word)
}

pub(crate) fn simple_commands(script: &str) -> Vec<Simple> {
    simple_commands_at(script, 0)
}

fn simple_commands_at(script: &str, depth: u8) -> Vec<Simple> {
    let (plain, _) = heredocs(script);
    let mut out = Vec::new();
    for s in plain_commands(&plain) {
        match inner_script(&s) {
            Some(inner) if depth < 3 => out.extend(simple_commands_at(&inner, depth + 1)),
            _ => out.push(s),
        }
    }
    if depth < 3 {
        for body in shell_fed_heredocs(script) {
            out.extend(simple_commands_at(&body, depth + 1));
        }
    }
    out
}

fn is_shell(program: &str) -> bool {
    matches!(program, "bash" | "sh" | "zsh")
}

fn inner_script(s: &Simple) -> Option<String> {
    let (program, args) = s.program()?;
    if program == "eval" {
        return (!args.is_empty()).then(|| args.join(" "));
    }
    if matches!(program.as_str(), "echo" | "printf") {
        return None;
    }
    if !is_shell(&program) {
        return s
            .words
            .windows(3)
            .find_map(|w| (is_shell(&base(&w[0])) && w[1] == "-c").then(|| w[2].clone()));
    }
    let mut args = args.into_iter();
    while let Some(a) = args.next() {
        if !a.starts_with('-') || a == "--" {
            return None;
        }
        if matches!(a, "-o" | "-O") {
            args.next();
            continue;
        }
        if a.len() > 1 && !a.starts_with("--") && a[1..].contains('c') {
            return args.next().map(str::to_owned);
        }
    }
    None
}

fn shell_fed_heredocs(script: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut lines = script.lines();
    while let Some(line) = lines.next() {
        let Some(delim) = heredoc_delimiter(line) else {
            continue;
        };
        let mut body = String::new();
        for l in lines.by_ref() {
            if l.trim() == delim {
                break;
            }
            body.push_str(l);
            body.push('\n');
        }
        let before = &line[..line.find("<<").unwrap_or(line.len())];
        let fed = plain_commands(before)
            .last()
            .and_then(Simple::program)
            .is_some_and(|(program, args)| {
                is_shell(&program) && args.iter().all(|a| a.starts_with('-') && !a.contains('c'))
            });
        if fed {
            out.push(body);
        }
    }
    out
}

fn plain_commands(script: &str) -> Vec<Simple> {
    split_commands(script)
        .into_iter()
        .map(|words| {
            let mut s = Simple::default();
            for w in words {
                if w.written {
                    s.written.push(w.text);
                } else {
                    s.words.push(w.text);
                }
            }
            s
        })
        .filter(|s| !s.words.is_empty())
        .collect()
}

#[derive(Debug, Clone)]
pub(crate) struct Cwd {
    pub dir: Option<PathBuf>,
}

impl Cwd {
    pub fn step(&mut self, script: &str, result: Option<&str>) -> Vec<(Simple, Option<PathBuf>)> {
        let mut dir = self.dir.clone();
        let mut out = Vec::new();
        for c in simple_commands(script) {
            if c.words.first().map(String::as_str) == Some("cd") {
                dir = match c.words.get(1).map(String::as_str) {
                    Some(d) if Path::new(d).is_absolute() => Some(lexical(Path::new(d))),
                    Some(d) if !d.starts_with('~') && !d.starts_with('$') && d != "-" => {
                        dir.as_ref().map(|base| lexical(&base.join(d)))
                    }
                    _ => None,
                };
            }
            out.push((c, dir.clone()));
        }
        self.dir = dir;
        if let Some(r) = result {
            if let Some(pos) = r.rfind("Shell cwd was reset to ") {
                let rest = &r[pos + "Shell cwd was reset to ".len()..];
                let d = rest.lines().next().unwrap_or("").trim();
                if !d.is_empty() {
                    self.dir = Some(PathBuf::from(d));
                }
            }
        }
        out
    }
}

pub(crate) fn lexical(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            std::path::Component::ParentDir => {
                out.pop();
            }
            std::path::Component::CurDir => {}
            other => out.push(other.as_os_str()),
        }
    }
    out
}

pub(crate) fn output_lines(result: &str) -> Vec<&str> {
    result
        .lines()
        .map(str::trim_end)
        .filter(|l| !l.trim().is_empty())
        .filter(|l| !l.starts_with("Shell cwd was reset to "))
        .collect()
}

pub(crate) fn chip_asks(turns: &[StoredTurn]) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    for (call, result) in pairs(turns) {
        let Some(result) = result else { continue };
        let loaded = output_lines(&turns[result].text)
            .first()
            .is_some_and(|l| names::is_chip_line(l));
        if !loaded {
            continue;
        }
        if let Some(name) = asked_chip(&turns[call]) {
            out.push((call, name));
        }
    }
    out
}

fn asked_chip(turn: &StoredTurn) -> Option<String> {
    let (tool, input) = input(turn)?;
    if names::is_chip_tool(tool) {
        return crate::chips::name(input.get("name")?.as_str()?);
    }
    let script = script(turn)?;
    simple_commands(&script).iter().find_map(|c| {
        let (program, args) = c.program()?;
        match args.as_slice() {
            ["chip", "show", name] if names::is_program(&program) => crate::chips::name(name),
            _ => None,
        }
    })
}

pub(crate) fn exit_code(result: &str) -> Option<i64> {
    let t = result.trim_start();
    let rest = t
        .strip_prefix("Exit code: ")
        .or_else(|| t.strip_prefix("Exit code "))?;
    let n: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    n.parse().ok()
}
