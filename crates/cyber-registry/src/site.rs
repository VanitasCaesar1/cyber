use std::fmt::Write as _;

use cyber_core::packs::manifest::Kind;
use cyber_core::packs::registry::{Index, IndexPack, Settings};
use cyber_core::packs::validate::{filter_words, theme_lines};
use time::format_description::well_known::Rfc3339;

use crate::check::Listed;

const CSP: &str = "default-src 'none'; style-src 'self'; img-src 'self' data:; font-src 'self'";

pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}

pub fn encode_segment(segment: &str) -> String {
    let mut out = String::with_capacity(segment.len());
    for byte in segment.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            out.push(char::from(byte));
        } else {
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

fn encode_path(path: &str) -> String {
    path.split('/')
        .filter(|segment| !segment.is_empty())
        .map(encode_segment)
        .collect::<Vec<_>>()
        .join("/")
}

pub fn tree_url(repo: &str, commit: &str, path: &str) -> String {
    let name = repo.strip_prefix("https://github.com/").unwrap_or(repo);
    let mut url = format!("https://github.com/{}", encode_path(name));
    let _ = write!(url, "/tree/{}", encode_segment(commit));
    let path = encode_path(path);
    if !path.is_empty() {
        url.push('/');
        url.push_str(&path);
    }
    url
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Current {
    Home,
    Packs,
    Themes,
    Submit,
}

struct Frame<'a> {
    title: &'a str,
    body_class: &'a str,
    current: Current,
    prefix: &'a str,
}

fn input_words(input: &str) -> &'static str {
    match input {
        "sessions" => "session records with their task, notes touched and handoff",
        "notes" => "the notes it works on, in full",
        "turns" => "transcript turns that mention the note, already redacted",
        "human_confirmed" => "text a human restored with cyber revert",
        _ => "an input cyber does not describe here",
    }
}

const GH_SVG: &str = "<svg class=\"hp-gh\" viewBox=\"0 0 16 16\" fill=\"currentColor\" aria-hidden=\"true\" focusable=\"false\"><path d=\"M8 0C3.58 0 0 3.58 0 8c0 3.54 2.29 6.53 5.47 7.59.4.07.55-.17.55-.38 0-.19-.01-.82-.01-1.49-2.01.37-2.53-.49-2.69-.94-.09-.23-.48-.94-.82-1.13-.28-.15-.68-.52-.01-.53.63-.01 1.08.58 1.23.82.72 1.21 1.87.87 2.33.66.07-.52.28-.87.51-1.07-1.78-.2-3.64-.89-3.64-3.95 0-.87.31-1.59.82-2.15-.08-.2-.36-1.02.08-2.12 0 0 .67-.21 2.2.82.64-.18 1.32-.27 2-.27.68 0 1.36.09 2 .27 1.53-1.04 2.2-.82 2.2-.82.44 1.1.16 1.92.08 2.12.51.56.82 1.27.82 2.15 0 3.07-1.87 3.75-3.65 3.95.29.25.54.73.54 1.48 0 1.07-.01 1.93-.01 2.2 0 .21.15.46.55.38A8.013 8.013 0 0016 8c0-4.42-3.58-8-8-8z\"/></svg>";

pub const TAGLINE: &str = "Correct an agent once. Every agent remembers.";

type FootLink = (&'static str, String, bool);

fn foot_cols(p: &str, repo: &str) -> String {
    let cols: [(&str, Vec<FootLink>); 3] = [
        (
            "Product",
            vec![
                ("Install", format!("{p}index.html#install"), false),
                ("Safety", format!("{p}index.html#safety"), false),
                ("Packs", format!("{p}packs.html"), false),
                ("Themes", format!("{p}themes.html"), false),
                ("Submit a pack", format!("{p}submit.html"), false),
                ("Cyber.app", format!("{p}index.html#install-app"), false),
            ],
        ),
        (
            "Docs",
            vec![
                ("Introduction", format!("{p}docs/index.html"), false),
                ("Quick start", format!("{p}docs/quick-start.html"), false),
                ("Commands", format!("{p}docs/commands.html"), false),
                ("Architecture", format!("{p}docs/architecture.html"), false),
                ("Security", format!("{p}docs/security.html"), false),
                ("Limits", format!("{p}docs/limits.html"), false),
            ],
        ),
        (
            "Project",
            vec![
                ("Star on GitHub", repo.to_owned(), true),
                ("Releases", format!("{repo}/releases"), true),
                ("Changelog", format!("{repo}/blob/main/CHANGELOG.md"), true),
                ("Issues", format!("{repo}/issues"), true),
                ("Roadmap", format!("{p}docs/roadmap.html"), false),
                ("Contributing", format!("{p}docs/contributing.html"), false),
            ],
        ),
    ];
    let mut out = String::new();
    for (head, links) in cols {
        let _ = write!(
            out,
            "<nav class=\"hp-foot-col\" aria-label=\"{head}\"><p class=\"hp-foot-head\">{head}</p><ul>"
        );
        for (name, href, away) in links {
            let arrow = if away {
                "<span class=\"hp-away\" aria-hidden=\"true\"> \u{2197}</span>"
            } else {
                ""
            };
            let _ = write!(
                out,
                "<li><a href=\"{}\">{name}{arrow}</a></li>",
                escape(&href)
            );
        }
        out.push_str("</ul></nav>");
    }
    out
}

fn page(frame: &Frame, settings: &Settings, generated: &str, main: &str) -> String {
    let p = frame.prefix;
    let current = |which: Current| {
        if frame.current == which {
            " class=\"hp-nav-current\" aria-current=\"page\""
        } else {
            ""
        }
    };
    let stamp = if frame.current == Current::Home {
        format!(
            "<a href=\"{}\">Source</a>, MIT licence",
            escape(&settings.repo)
        )
    } else {
        format!(
            "<a href=\"{p}index.json\">index.json</a>, generated {}",
            escape(generated),
            p = escape(p)
        )
    };
    let mut out = String::new();
    let _ = write!(
        out,
        "<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
         <meta http-equiv=\"Content-Security-Policy\" content=\"{csp}\">\n\
         <title>{title} | cyber</title>\n\
         <link rel=\"icon\" type=\"image/svg+xml\" href=\"{p}icon.svg\">\n\
         <link rel=\"stylesheet\" href=\"{p}cyber.css\">\n\
         <link rel=\"stylesheet\" href=\"{p}registry.css\">\n</head>\n\
         <body class=\"hp-page {body}\">\n\
         <a class=\"hp-skip\" href=\"#main\">Skip to the content</a>\n\
         <div class=\"hp-content\">\n\
         <header class=\"hp-topbar\">\
         <a class=\"hp-home\" href=\"{p}index.html\"{home}>{mark}<span class=\"hp-name\">Cyber</span></a>\
         <nav class=\"hp-nav\" aria-label=\"Site\">\
         <a href=\"{p}docs/index.html\">Docs</a><span class=\"hp-sep\"> | </span>\
         <a href=\"{p}packs.html\"{packs}>Packs</a><span class=\"hp-sep\"> | </span>\
         <a href=\"{p}themes.html\"{themes}>Themes</a><span class=\"hp-sep\"> | </span>\
         <a href=\"{p}submit.html\"{submit_current}>Submit</a></nav>\
         <div class=\"hp-acts\">\
         <a class=\"hp-star\" href=\"{repo}\" aria-label=\"Star Cyber on GitHub\">{gh}<span>Star</span></a>\
         <a class=\"hp-get\" href=\"{p}index.html#install\">Get Cyber <span aria-hidden=\"true\">\u{2193}</span></a>\
         </div></header>\n\
         <main class=\"hp-main\" id=\"main\">\n{main}</main>\n\
         <footer class=\"hp-footer\">\
         <div class=\"hp-foot-top\"><div class=\"hp-foot-brand\">\
         <a class=\"hp-foot-home\" href=\"{p}index.html\" aria-label=\"Cyber, home\">{foot_mark}<span aria-hidden=\"true\">Cyber</span></a>\
         <p class=\"hp-foot-line\">{tagline}</p>\
         <p class=\"hp-foot-note\">Local by design: Cyber\u{2019}s own code has no HTTP client.</p></div>\
         <div class=\"hp-foot-cols\">{cols}</div></div>\
         <div class=\"hp-foot-bot\"><p>{stamp}</p>\
         <a class=\"hp-star\" href=\"{repo}\">{gh}<span>Star on GitHub</span></a></div>\
         </footer>\n\
         </div>\n</body>\n</html>\n",
        csp = escape(CSP),
        title = escape(frame.title),
        body = escape(frame.body_class),
        mark = cyber_theme::mark_svg("hp-mark"),
        foot_mark = cyber_theme::mark_svg("hp-foot-mark"),
        home = if frame.current == Current::Home {
            " aria-current=\"page\""
        } else {
            ""
        },
        packs = current(Current::Packs),
        themes = current(Current::Themes),
        repo = escape(&settings.repo),
        gh = GH_SVG,
        tagline = TAGLINE,
        cols = foot_cols(p, &settings.repo),
        submit_current = current(Current::Submit),
        p = escape(p),
    );
    out
}

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

fn install_command(name: &str) -> String {
    format!("cyber add {name} --registry ~/Downloads/index.json")
}

fn meta(pack: &IndexPack, listed: &Listed) -> String {
    let mut parts = Vec::new();
    let authors: Vec<String> = pack.authors.iter().map(|a| escape(a)).collect();
    parts.push(format!(
        "<span class=\"hp-user\">by {}</span>",
        authors.join(", ")
    ));
    parts.push(format!("v{}", escape(&pack.version)));
    let theme = listed.manifest.kind == Kind::Theme;
    parts.push(if theme { "theme pack" } else { "pass pack" }.to_owned());
    let mut evidence = format!("reviewed {}", listed.review.at.date());
    if !theme {
        let tests = listed.validation.cases.len();
        let _ = write!(
            evidence,
            ", {}",
            plural(tests, "fixture test", "fixture tests")
        );
    }
    parts.push(format!(
        "<span class=\"hp-evidence\">{}</span>",
        escape(&evidence)
    ));
    if theme {
        let mut kinds = Vec::new();
        if pack.theme_contract.is_some() {
            kinds.push("web");
        }
        if pack.desktop_theme_format.is_some() {
            kinds.push("desktop");
        }
        parts.push(format!("{} theme", kinds.join(" and ")));
    } else {
        let many = listed.validation.passes.len() > 1;
        for (name, pass) in &listed.validation.passes {
            let reads: Vec<&str> = pass.reads.iter().map(|r| r.as_str()).collect();
            let mut words = format!("reads {}; {}", reads.join(", "), filter_words(pass));
            if many {
                words = format!("{name}: {words}");
            }
            parts.push(escape(&words));
        }
    }
    parts.push(format!(
        "<span class=\"hp-install\">{}</span>",
        escape(&install_command(&pack.name))
    ));
    parts
        .iter()
        .map(|part| format!("<span>{part}</span>"))
        .collect::<Vec<_>>()
        .join("<span class=\"hp-sep\"> | </span>")
}

fn row(rank: Option<usize>, pack: &IndexPack, listed: &Listed, prefix: &str) -> String {
    let kind = if listed.manifest.kind == Kind::Theme {
        "hp-item-theme"
    } else {
        "hp-item-pack"
    };
    let domain = pack
        .repo
        .strip_prefix("https://")
        .unwrap_or(pack.repo.as_str());
    format!(
        "<li class=\"hp-item {kind}\"><span class=\"hp-rank\">{rank}</span>\
         <span class=\"hp-vote\"></span>\
         <span class=\"hp-title\"><a class=\"hp-title-link\" href=\"{prefix}packs/{href}.html\">{name}</a> \
         <span class=\"hp-domain\">({domain})</span></span>\
         <p class=\"hp-desc\">{description}</p>\
         <div class=\"hp-meta\">{meta}</div></li>\n",
        rank = rank.map_or_else(String::new, |n| format!("{n}.")),
        prefix = escape(prefix),
        href = escape(&encode_segment(&pack.name)),
        name = escape(&pack.name),
        domain = escape(domain),
        description = escape(&pack.description),
        meta = meta(pack, listed),
    )
}

const INTRO: &str = "A pack is text cyber copies into a workspace and never runs. \
Every listed version passed the checks and a fresh-context review shown on its page.";

fn list_page(
    frame: &Frame,
    settings: &Settings,
    generated: &str,
    heading: &str,
    counts: &str,
    rows: &[(&IndexPack, &Listed)],
    nothing: &str,
) -> String {
    let mut main = format!(
        "<h1>{}</h1>\n<p class=\"hp-notice\">{}</p>\n<p class=\"hp-notice\">{} <a href=\"{p}index.json\">index.json</a></p>\n",
        escape(heading),
        escape(INTRO),
        escape(counts),
        p = escape(frame.prefix),
    );
    if rows.is_empty() {
        let _ = writeln!(main, "<p class=\"hp-notice\">{}</p>", escape(nothing));
    } else {
        main.push_str("<ol class=\"hp-items\">\n");
        for (n, (pack, listed)) in rows.iter().enumerate() {
            main.push_str(&row(Some(n + 1), pack, listed, frame.prefix));
        }
        main.push_str("</ol>\n");
    }
    page(frame, settings, generated, &main)
}

const ENTRY_TEMPLATE: &str = "protocol = \"CYBER_V1\"
name = \"my-pack\"
repo = \"https://github.com/OWNER/REPO\"
repo_id = 0
owner_id = 0
path = \"packs/my-pack\"
commit = \"FULL-COMMIT-SHA\"
maintainers = [\"YOUR-GITHUB-LOGIN\"]
";

fn submit_page(settings: &Settings, generated: &str) -> String {
    let frame = Frame {
        title: "Submit a pack",
        body_class: "hp-page-registry-submit",
        current: Current::Submit,
        prefix: "",
    };
    let new_file = format!(
        "{}/new/main/registry/packs?filename=my-pack.toml&value={}",
        settings.repo,
        encode_segment(ENTRY_TEMPLATE)
    );
    let licences = settings
        .licenses
        .iter()
        .map(|l| escape(l))
        .collect::<Vec<_>>()
        .join(", ");
    let main = format!(
        "<h1>Submit a pack</h1>\n\
         <p class=\"hp-notice\">A pack is listed here once it passes the registry's checks and a fresh-context review. \
         You open one pull request that adds one file; a maintainer runs the review.</p>\n\
         <div class=\"hp-md\">\n<ol>\n\
         <li><p><strong>Put the pack in a public GitHub repository,</strong> with a <code>LICENSE</code> file. \
         The licence must be one of {licences}. A pass pack needs fixture tests. \
         <a href=\"docs/writing-packs.html\">Writing a pack</a> says what goes in it.</p></li>\n\
         <li><p><strong>Check it on your machine.</strong> Both must pass:</p>\n\
         <pre class=\"hp-code\">cyber packs check ./my-pack\ncyber packs test ./my-pack</pre></li>\n\
         <li><p><strong>Find the repository's ids,</strong> which the entry pins so a renamed or transferred repository is noticed:</p>\n\
         <pre class=\"hp-code\">gh api repos/OWNER/REPO --jq '.id, .owner.id'</pre></li>\n\
         <li><p><strong>Write the entry,</strong> <code>registry/packs/&lt;name&gt;.toml</code>, pinned to a full commit:</p>\n\
         <pre class=\"hp-code\">{template}</pre></li>\n\
         <li><p><strong>Open a pull request that adds only that file.</strong> A pull request that changes anything else fails. \
         A maintainer runs the review from <code>main</code> and commits it; a review file you add is deleted. \
         When the review confirms, the next build lists the pack.</p></li>\n\
         </ol>\n</div>\n\
         <p><a class=\"hp-get\" href=\"{new_file}\">Start the entry on GitHub <span aria-hidden=\"true\">\u{2197}</span></a></p>\n\
         <p class=\"hp-notice\">The button opens GitHub's new file page with the template filled in; \
         GitHub forks the repository for you and offers the pull request. \
         The full rules are in <a href=\"{rules}\">registry/README.md</a>.</p>\n",
        template = escape(ENTRY_TEMPLATE.trim_end()),
        new_file = escape(&new_file),
        rules = escape(&format!("{}/blob/main/registry/README.md", settings.repo)),
    );
    page(&frame, settings, generated, &main)
}

fn file_order(path: &str) -> (usize, &str) {
    let rank = match path {
        "README.md" => 0,
        "LICENSE" | "LICENSE.md" => 1,
        "pack.toml" => 2,
        p if p.starts_with("passes/") => 3,
        p if p.starts_with("prompts/") => 4,
        p if p.starts_with("personas/") => 5,
        p if p.starts_with("templates/") => 6,
        "theme.css" => 7,
        "theme.json" => 8,
        p if p.starts_with("tests/") => 9,
        _ => 10,
    };
    (rank, path)
}

fn pack_page(settings: &Settings, generated: &str, pack: &IndexPack, listed: &Listed) -> String {
    let theme = listed.manifest.kind == Kind::Theme;
    let frame = Frame {
        title: &pack.name,
        body_class: "hp-page-registry-pack",
        current: if theme {
            Current::Themes
        } else {
            Current::Packs
        },
        prefix: "../",
    };
    let mut main = format!(
        "<h1 class=\"hp-sr\">{}</h1>\n<ol class=\"hp-items\">\n{}</ol>\n<article class=\"hp-post\">\n",
        escape(&pack.name),
        row(None, pack, listed, "../"),
    );

    let list = |items: &[String]| escape(&items.join(", "));
    let _ = write!(
        main,
        "<section class=\"hp-pack-box\">\n<h2>About</h2>\n\
         <p>maintainers: <span class=\"hp-user\">{maintainers}</span></p>\n\
         <p>owner: <span class=\"hp-user\">{owner}</span>{first}</p>\n\
         <p>licence: {license}</p>\n</section>\n",
        maintainers = list(&pack.maintainers),
        owner = escape(&pack.owner),
        first = if pack.first_party {
            " (first-party)"
        } else {
            ""
        },
        license = escape(&pack.license),
    );

    let shown = pack
        .repo
        .strip_prefix("https://")
        .unwrap_or(pack.repo.as_str());
    let _ = write!(
        main,
        "<section class=\"hp-pack-box\">\n<h2>Source</h2>\n\
         <p>repository: {repo}</p>\n<p>directory: {path}</p>\n<p>commit: {commit}</p>\n\
         <p><a href=\"{href}\">{repo}//{path}@{commit}</a></p>\n\
         <p>pack hash: {hash}</p>\n</section>\n",
        repo = escape(shown),
        path = escape(&pack.path),
        commit = escape(&pack.commit),
        href = escape(&tree_url(&pack.repo, &pack.commit, &pack.path)),
        hash = escape(&pack.pack_hash),
    );

    let _ = write!(
        main,
        "<section class=\"hp-install-box\">\n<h2>Install</h2>\n\
         <p>Download <a href=\"../index.json\">index.json</a>, the registry's list with each pack's review, then run:</p>\n\
         <pre class=\"hp-code\">{}</pre>\n\
         <p>Cyber fetches the pack at the pinned commit, refuses it if its content differs from the listed one, and reviews it before it copies anything.</p>\n</section>\n",
        escape(&install_command(&pack.name)),
    );

    if theme {
        main.push_str(
            "<section class=\"hp-pack-box\">\n<h2>Theme</h2>\n<ul class=\"hp-passes\">\n",
        );
        for line in theme_lines(&listed.files, &listed.manifest) {
            let _ = writeln!(main, "<li>{}</li>", escape(&line));
        }
        main.push_str("</ul>\n</section>\n");
    }
    for (name, pass) in &listed.validation.passes {
        let _ = write!(
            main,
            "<section class=\"hp-pack-box\">\n<h2>Pass {}</h2>\n<ul class=\"hp-passes\">\n",
            escape(name)
        );
        for input in &pass.reads {
            let _ = writeln!(
                main,
                "<li>{}: {}</li>",
                escape(input.as_str()),
                escape(input_words(input.as_str()))
            );
        }
        let calls = if pass.per_note {
            "one call per note"
        } else {
            "one call for all notes"
        };
        let _ = writeln!(
            main,
            "<li>{}</li>\n<li>{}</li>\n</ul>\n</section>",
            escape(calls),
            escape(&filter_words(pass))
        );
    }

    let review = &listed.review;
    let verdict = match review.verdict {
        cyber_core::records::Verdict::Confirm => "confirm",
        cyber_core::records::Verdict::Reject => "reject",
        cyber_core::records::Verdict::Revert => "revert",
    };
    let _ = write!(
        main,
        "<section class=\"hp-pack-box\">\n<h2>Review</h2>\n\
         <p>review {id}: {verdict}, {date}</p>\n<p>reviewer: {reviewer}</p>\n<p>{notes}</p>\n",
        id = escape(&review.id),
        verdict = escape(verdict),
        date = review.at.date(),
        reviewer = escape(&review.reviewer),
        notes = escape(&review.notes),
    );
    if !review.findings.is_empty() || !review.warnings.is_empty() {
        main.push_str("<ul class=\"hp-passes\">\n");
        for finding in &review.findings {
            let _ = writeln!(main, "<li>finding: {}</li>", escape(finding));
        }
        for warning in &review.warnings {
            let _ = writeln!(main, "<li>warning: {}</li>", escape(warning));
        }
        main.push_str("</ul>\n");
    }
    main.push_str("</section>\n");

    let mut files: Vec<(&str, &[u8])> = listed.files.iter().collect();
    files.sort_by(|a, b| file_order(a.0).cmp(&file_order(b.0)));
    for (path, bytes) in files {
        let _ = write!(
            main,
            "<section class=\"hp-pack-box\">\n<h2>{} ({} bytes)</h2>\n<pre class=\"hp-code\">{}</pre>\n</section>\n",
            escape(path),
            bytes.len(),
            escape(&String::from_utf8_lossy(bytes)),
        );
    }
    main.push_str("</article>\n");
    page(&frame, settings, generated, &main)
}

pub fn pages(
    settings: &Settings,
    index: &Index,
    listed: &[&Listed],
    landing: Option<&str>,
) -> Vec<(String, String)> {
    let generated = index
        .generated
        .format(&Rfc3339)
        .unwrap_or_else(|_| index.generated.to_string());
    let rows: Vec<(&IndexPack, &Listed)> = index
        .packs
        .iter()
        .filter_map(|pack| {
            listed
                .iter()
                .find(|l| l.entry.name == pack.name)
                .map(|l| (pack, *l))
        })
        .collect();
    let themes: Vec<(&IndexPack, &Listed)> = rows
        .iter()
        .filter(|(_, l)| l.manifest.kind == Kind::Theme)
        .copied()
        .collect();

    let counts = format!(
        "{}: {} first-party, {} by other owners",
        plural(rows.len(), "pack", "packs"),
        index.counts.first_party,
        index.counts.other_owners
    );
    let mut out = vec![(
        "packs.html".to_owned(),
        list_page(
            &Frame {
                title: "Packs",
                body_class: "hp-page-registry-index",
                current: Current::Packs,
                prefix: "",
            },
            settings,
            &generated,
            "Packs",
            &counts,
            &rows,
            "Nothing is listed yet.",
        ),
    )];
    out.push((
        "themes.html".to_owned(),
        list_page(
            &Frame {
                title: "Themes",
                body_class: "hp-page-registry-themes",
                current: Current::Themes,
                prefix: "",
            },
            settings,
            &generated,
            "Themes",
            &plural(themes.len(), "theme pack", "theme packs"),
            &themes,
            "No theme is listed yet.",
        ),
    ));
    out.push(("submit.html".to_owned(), submit_page(settings, &generated)));
    if let Some(main) = landing {
        let html = if is_whole_page(main) {
            main.to_owned()
        } else {
            page(
                &Frame {
                    title: "One brain, many agents",
                    body_class: "hp-page-about",
                    current: Current::Home,
                    prefix: "",
                },
                settings,
                &generated,
                main,
            )
        };
        out.push(("index.html".to_owned(), html));
    }
    for (pack, listed) in rows {
        out.push((
            format!("packs/{}.html", encode_segment(&pack.name)),
            pack_page(settings, &generated, pack, listed),
        ));
    }
    if landing.is_some() {
        for (_, html) in &mut out {
            *html = with_fonts(html);
        }
    }
    out
}

fn with_fonts(html: &str) -> String {
    let tail = "registry.css\">";
    let Some(end) = html.find(tail) else {
        return html.to_owned();
    };
    let start = html[..end].rfind("href=\"").map_or(end, |i| i + 6);
    let prefix = &html[start..end];
    let at = end + tail.len();
    format!(
        "{}\n<link rel=\"stylesheet\" href=\"{prefix}fonts/fonts.css\">{}",
        &html[..at],
        &html[at..]
    )
}

fn is_whole_page(text: &str) -> bool {
    let mut rest = text.trim_start();
    while let Some(after) = rest.strip_prefix("<!--") {
        match after.find("-->") {
            Some(end) => rest = after[end + 3..].trim_start(),
            None => return false,
        }
    }
    rest.get(..9)
        .is_some_and(|head| head.eq_ignore_ascii_case("<!doctype"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_landing_with_a_doctype_is_a_whole_page() {
        assert!(is_whole_page("<!doctype html>\n<html></html>"));
        assert!(is_whole_page("  <!DOCTYPE html><html></html>"));
        assert!(is_whole_page("<!-- note -->\n<!doctype html>"));
        assert!(!is_whole_page(
            "<!-- The landing page: a fragment -->\n<div>hi</div>"
        ));
        assert!(!is_whole_page("<div>hi</div>"));
        assert!(!is_whole_page("<!-- unclosed"));
    }

    #[test]
    fn escape_covers_the_five_characters_and_nothing_else() {
        assert_eq!(
            escape("<script>alert(\"x\" & 'y')</script>"),
            "&lt;script&gt;alert(&quot;x&quot; &amp; &#39;y&#39;)&lt;/script&gt;"
        );
        assert_eq!(escape("plain text, é, ü"), "plain text, é, ü");
        assert_eq!(escape("&amp;"), "&amp;amp;");
    }

    #[test]
    fn segments_are_percent_encoded_byte_by_byte() {
        assert_eq!(
            encode_segment("glossary-terms_1.0~x"),
            "glossary-terms_1.0~x"
        );
        assert_eq!(encode_segment("a b"), "a%20b");
        assert_eq!(encode_segment("a/b?c#d%"), "a%2Fb%3Fc%23d%25");
        assert_eq!(encode_segment("é"), "%C3%A9");
        assert_eq!(encode_segment("\"<>"), "%22%3C%3E");
    }

    #[test]
    fn a_tree_link_has_each_path_segment_encoded() {
        assert_eq!(
            tree_url(
                "https://github.com/alice/cyber-packs",
                "3f2c1a9e0b4d7c6e5f8a9b0c1d2e3f4a5b6c7d8e",
                "packs/My Pack"
            ),
            "https://github.com/alice/cyber-packs/tree/3f2c1a9e0b4d7c6e5f8a9b0c1d2e3f4a5b6c7d8e/packs/My%20Pack"
        );
        assert_eq!(
            tree_url("https://github.com/a/b", "abc", ""),
            "https://github.com/a/b/tree/abc"
        );
        let url = tree_url("https://github.com/a/b", "abc", "x?y#z/..%2f");
        assert_eq!(url, "https://github.com/a/b/tree/abc/x%3Fy%23z/..%252f");
    }

    #[test]
    fn files_are_shown_in_the_designs_order() {
        let mut paths = vec![
            "tests/a/case.toml",
            "theme.json",
            "templates/t.md",
            "personas/p.md",
            "LICENSE",
            "passes/p.toml",
            "pack.toml",
            "theme.css",
            "prompts/p.md",
            "README.md",
        ];
        paths.sort_by_key(|p| file_order(p));
        assert_eq!(
            paths,
            [
                "README.md",
                "LICENSE",
                "pack.toml",
                "passes/p.toml",
                "prompts/p.md",
                "personas/p.md",
                "templates/t.md",
                "theme.css",
                "theme.json",
                "tests/a/case.toml",
            ]
        );
    }

    #[test]
    fn counts_agree_in_number() {
        assert_eq!(plural(1, "pack", "packs"), "1 pack");
        assert_eq!(plural(0, "pack", "packs"), "0 packs");
        assert_eq!(plural(26, "pack", "packs"), "26 packs");
    }
}
