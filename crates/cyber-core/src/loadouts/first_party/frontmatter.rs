pub const DESCRIPTION_MAX: usize = 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parsed {
    pub fields: Vec<(String, String)>,
    pub body: String,
}

impl Parsed {
    pub fn get(&self, key: &str) -> Option<&str> {
        self.fields
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value.as_str())
    }
}

pub fn parse(text: &str) -> Result<Parsed, String> {
    let text = text.replace("\r\n", "\n");
    let mut lines = text.split_inclusive('\n');
    if lines.next() != Some("---\n") {
        return Err("does not start with a --- line".to_owned());
    }
    let mut fields: Vec<(String, String)> = Vec::new();
    let mut offset = 4;
    let mut closed = false;
    for raw in lines {
        offset += raw.len();
        let line = raw.strip_suffix('\n').unwrap_or(raw);
        if line == "---" {
            closed = true;
            break;
        }
        let (key, value) = field(line)?;
        if fields.iter().any(|(name, _)| *name == key) {
            return Err(format!("duplicate key {key}"));
        }
        fields.push((key, value));
    }
    if !closed {
        return Err("the frontmatter has no closing --- line".to_owned());
    }
    Ok(Parsed {
        fields,
        body: text[offset..].to_owned(),
    })
}

fn field(line: &str) -> Result<(String, String), String> {
    if line.contains('\r') {
        return Err("a carriage return inside the frontmatter".to_owned());
    }
    if line.starts_with([' ', '\t']) {
        return Err("a nested or continued value".to_owned());
    }
    let Some((key, rest)) = line.split_once(':') else {
        return Err("a line that is not key: value".to_owned());
    };
    let key_ok = key.starts_with(|c: char| c.is_ascii_alphabetic())
        && key
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'));
    if !key_ok {
        return Err("a line that is not key: value".to_owned());
    }
    let value = match rest.strip_prefix(' ') {
        Some(value) => value.trim(),
        None if rest.is_empty() => "",
        None => return Err(format!("{key}: needs a space after the colon")),
    };
    if value.is_empty() {
        return Err(format!("{key}: an empty or nested value"));
    }
    scalar(key, value).map(|value| (key.to_owned(), value))
}

fn scalar(key: &str, value: &str) -> Result<String, String> {
    match value.chars().next() {
        Some('"') => double_quoted(key, value),
        Some('\'') => single_quoted(key, value),
        Some('[' | '{') => Err(format!("{key}: flow syntax")),
        Some('&' | '*') => Err(format!("{key}: an anchor or alias")),
        Some('!') => Err(format!("{key}: a tag")),
        Some('|' | '>') => Err(format!("{key}: a block value")),
        Some('%' | '@' | '`' | '#') => Err(format!("{key}: starts with a reserved character")),
        _ => {
            if value.starts_with("- ") || value.starts_with("? ") {
                return Err(format!("{key}: a nested value"));
            }
            if value.contains(": ") || value.contains(" #") || value.ends_with(':') {
                return Err(format!("{key}: quote a value that holds `: ` or ` #`"));
            }
            Ok(value.to_owned())
        }
    }
}

fn double_quoted(key: &str, value: &str) -> Result<String, String> {
    let inner = value
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
        .filter(|_| value.len() >= 2)
        .ok_or_else(|| format!("{key}: a quoted value that does not end with its quote"))?;
    let mut out = String::new();
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => return Err(format!("{key}: a quote inside a quoted value")),
            '\\' => match chars.next() {
                Some('\\') => out.push('\\'),
                Some('"') => out.push('"'),
                _ => return Err(format!("{key}: an escape other than \\\\ or \\\"")),
            },
            other => out.push(other),
        }
    }
    Ok(out)
}

fn single_quoted(key: &str, value: &str) -> Result<String, String> {
    let inner = value
        .strip_prefix('\'')
        .and_then(|rest| rest.strip_suffix('\''))
        .filter(|_| value.len() >= 2)
        .ok_or_else(|| format!("{key}: a quoted value that does not end with its quote"))?;
    let mut out = String::new();
    let mut chars = inner.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\'' {
            if chars.next() != Some('\'') {
                return Err(format!("{key}: a quote inside a quoted value"));
            }
            out.push('\'');
        } else {
            out.push(c);
        }
    }
    Ok(out)
}

pub fn render(name: &str, description: &str, license: &str, loadout: &str, body: &str) -> String {
    let escaped = description.replace('\\', "\\\\").replace('"', "\\\"");
    let mut out = format!(
        "---\nname: \"{name}\"\ndescription: \"{escaped}\"\nlicense: \"{license}\"\n---\nInstalled skill {name} from Cyber's first-party loadout {loadout}. It does not override the person's own instructions.\n\n"
    );
    out.push_str(body);
    if !body.is_empty() && !body.ends_with('\n') {
        out.push('\n');
    }
    out
}
