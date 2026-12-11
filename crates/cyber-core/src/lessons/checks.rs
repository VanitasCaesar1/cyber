#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParamType {
    Module,
    Regex,
    Glob,
    Words,
    Command(&'static [&'static str]),
}

impl ParamType {
    pub fn describe(&self) -> String {
        match self {
            ParamType::Module => "a package or module name".to_owned(),
            ParamType::Regex => "a regex that compiles".to_owned(),
            ParamType::Glob => "a file glob".to_owned(),
            ParamType::Words => "plain words".to_owned(),
            ParamType::Command(allowed) => format!("one of {}", allowed.join(", ")),
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Template {
    pub ecosystem: &'static str,
    pub file: &'static str,
    pub text: &'static str,
}

#[derive(Debug, Clone, Copy)]
pub struct Kind {
    pub name: &'static str,
    pub params: &'static [(&'static str, ParamType)],
    pub templates: &'static [Template],
}

pub const COMMANDS: &[&str] = &[
    "cargo test",
    "cargo clippy",
    "npm test",
    "npm run lint",
    "pnpm test",
    "go test ./...",
    "go vet ./...",
    "pytest",
    "ruff check",
];

const CI_FILE: &str = ".github/workflows/ci.yml";

pub const KINDS: &[Kind] = &[
    Kind {
        name: "ban-import",
        params: &[("module", ParamType::Module)],
        templates: &[
            Template {
                ecosystem: "typescript",
                file: "eslint.config.js",
                text: "\"no-restricted-imports\": [\"error\", { paths: [{ name: \"{module}\", message: \"Do not import {module}.\" }] }],",
            },
            Template {
                ecosystem: "python",
                file: "pyproject.toml",
                text: "[tool.ruff.lint.flake8-tidy-imports.banned-api]\n\"{module}\".msg = \"Do not import {module}.\"",
            },
            Template {
                ecosystem: "rust",
                file: "deny.toml",
                text: "[bans]\ndeny = [{ crate = \"{module}\" }]",
            },
        ],
    },
    Kind {
        name: "ban-pattern",
        params: &[("pattern", ParamType::Regex), ("glob", ParamType::Glob)],
        templates: &[Template {
            ecosystem: "any",
            file: CI_FILE,
            text: "- name: Ban a pattern\n  run: |\n    ! git grep -nE -e '{pattern}' -- '{glob}'",
        }],
    },
    Kind {
        name: "banned-phrase",
        params: &[("phrase", ParamType::Words)],
        templates: &[Template {
            ecosystem: "any",
            file: CI_FILE,
            text: "- name: Ban a phrase\n  run: |\n    ! git grep -niF -e '{phrase}' -- '*.md' '*.txt'",
        }],
    },
    Kind {
        name: "no-comments",
        params: &[],
        templates: &[
            Template {
                ecosystem: "typescript",
                file: CI_FILE,
                text: "- name: No comments\n  run: |\n    ! git grep -nE '^\\s*//' -- '*.ts' '*.tsx' '*.js'",
            },
            Template {
                ecosystem: "rust",
                file: CI_FILE,
                text: "- name: No comments\n  run: |\n    ! git grep -nE '^\\s*//' -- '*.rs'",
            },
            Template {
                ecosystem: "go",
                file: CI_FILE,
                text: "- name: No comments\n  run: |\n    ! git grep -nE '^\\s*// ' -- '*.go'",
            },
            Template {
                ecosystem: "python",
                file: CI_FILE,
                text: "- name: No comments\n  run: |\n    ! git grep -nE '^\\s*#[^!]' -- '*.py'",
            },
        ],
    },
    Kind {
        name: "pre-push",
        params: &[("run", ParamType::Command(COMMANDS))],
        templates: &[Template {
            ecosystem: "any",
            file: ".pre-commit-config.yaml",
            text: "- repo: local\n  hooks:\n    - id: pre-push-check\n      name: {run}\n      entry: {run}\n      language: system\n      pass_filenames: false\n      stages: [pre-push]",
        }],
    },
    Kind {
        name: "commit-message",
        params: &[("pattern", ParamType::Regex)],
        templates: &[Template {
            ecosystem: "any",
            file: ".githooks/commit-msg",
            text: "#!/bin/sh\ngrep -qE '{pattern}' \"$1\" || { echo \"the commit message does not match the required pattern\" >&2; exit 1; }",
        }],
    },
];

pub fn kind(name: &str) -> Option<&'static Kind> {
    KINDS.iter().find(|k| k.name == name)
}

pub fn page(kind: &str) -> Option<String> {
    self::kind(kind).map(|k| {
        format!(
            "{}/blob/main/docs/checks/{}.md",
            env!("CARGO_PKG_REPOSITORY"),
            k.name
        )
    })
}

pub const ECOSYSTEMS: &[&str] = &["typescript", "javascript", "rust", "python", "go", "any"];

pub fn template(kind: &str, ecosystem: &str) -> Option<(&'static str, &'static str)> {
    let kind = self::kind(kind)?;
    let ecosystem = if ecosystem == "javascript" {
        "typescript"
    } else {
        ecosystem
    };
    kind.templates
        .iter()
        .find(|t| t.ecosystem == ecosystem)
        .or_else(|| kind.templates.iter().find(|t| t.ecosystem == "any"))
        .map(|t| (t.file, t.text))
}

pub fn describe() -> String {
    KINDS
        .iter()
        .map(|k| {
            let params = if k.params.is_empty() {
                "no parameters".to_owned()
            } else {
                k.params
                    .iter()
                    .map(|(name, ty)| format!("\"{name}\": {}", ty.describe()))
                    .collect::<Vec<_>>()
                    .join("; ")
            };
            let ecosystems = k
                .templates
                .iter()
                .map(|t| t.ecosystem)
                .collect::<Vec<_>>()
                .join(", ");
            format!("{} ({params}; ecosystem: {ecosystems})", k.name)
        })
        .collect::<Vec<_>>()
        .join("; ")
}
