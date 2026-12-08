//! The open gaps of the coverage report (`docs/designs/coverage.md`, Open
//! gaps): what still asks for the person, one gap per row, the first that
//! applies.
//!
//! The two gaps that need no session ("hook missing" for a broken row or a
//! missing one the record holds `on`, and "hooked, not read") are decided by
//! [`hooks::fallback_gaps`], so the doctor and the views show the same ones
//! with or without a readable report. This module adds the gaps that need
//! sessions and words each one.

use std::collections::HashMap;

use time::OffsetDateTime;

use super::{Context, Miss, Open, OpenKind, Reason, Row};
use crate::config::Config;
use crate::hooks::{self, AgentDirs, GapKind, HookGap, RowAgent, RowState, StatusRow};

/// One eligible session of a row, for the gaps: when it started, and its
/// miss when it was one.
pub(super) struct Entry {
    pub started: OffsetDateTime,
    pub miss: Option<Miss>,
}

/// `hooks install --agent <agent>`.
fn install_command(agent: RowAgent) -> Vec<String> {
    ["hooks", "install", "--agent", agent.as_str()]
        .map(String::from)
        .to_vec()
}

/// A miss that says something is wrong with delivery, not that the person
/// turned it off or that no hook was there to run.
fn counts_toward_a_gap(entry: &Entry) -> Option<&Miss> {
    entry
        .miss
        .as_ref()
        .filter(|m| !matches!(m.reason, Reason::HooksOff | Reason::NoHookInstalled))
}

/// The gaps still open, one per row, in row order. `entries` holds each
/// row's eligible sessions, newest first, by row key.
pub(super) fn open_gaps(
    ctx: &Context,
    entries: &HashMap<String, Vec<Entry>>,
    cfg: &Config,
    dirs: &AgentDirs,
) -> Vec<Open> {
    let status: Vec<StatusRow> = ctx.rows.iter().filter_map(Row::status).collect();
    let session_free: HashMap<String, HookGap> = hooks::fallback_gaps(&status, cfg, dirs)
        .into_iter()
        .map(|g| (g.row.clone(), g))
        .collect();
    let mut out = Vec::new();
    for row in &ctx.rows {
        let (Some(state), Some(me)) = (row.state, row.status()) else {
            continue;
        };
        if matches!(
            state,
            RowState::Off | RowState::Excluded | RowState::NotAProfile
        ) || row.agent == RowAgent::Cursor
        {
            continue;
        }
        let key = row.key();
        let list = entries.get(&key).map(Vec::as_slice).unwrap_or(&[]);
        let n = list.iter().filter(|e| e.miss.is_some()).count();
        let label = hooks::row_label(&me, &status, ctx.user_home.as_deref());
        let gap = hook_gap(ctx, row, state, &label, list, n)
            .or_else(|| not_read(row, session_free.get(&key)))
            .or_else(|| missed_since_install(ctx, row, &label, list, n))
            .or_else(|| keep_missing(ctx, row, &label, list, n));
        out.extend(gap);
    }
    out
}

fn open(
    row: &Row,
    kind: OpenKind,
    reason: Option<Reason>,
    texts: (String, String, String),
) -> Open {
    let (sentence, menu, fix) = texts;
    Open {
        agent: row.agent,
        profile: row.profile.clone(),
        dir: row.dir.clone(),
        row: row.key(),
        kind,
        reason,
        sentence,
        menu,
        fix,
        command: None,
    }
}

/// "Hook missing": a broken row, a missing row the record holds `on`
/// (whatever its sessions), a never-hooked missing row with eligible
/// sessions, or a rules-only row with a `rules only` miss. Only Claude Code, Codex and
/// Gemini CLI rows have one.
fn hook_gap(
    ctx: &Context,
    row: &Row,
    state: RowState,
    label: &str,
    list: &[Entry],
    n: usize,
) -> Option<Open> {
    if !matches!(
        row.agent,
        RowAgent::ClaudeCode | RowAgent::Codex | RowAgent::Gemini
    ) {
        return None;
    }
    let kind = match state {
        RowState::Broken => GapKind::Broken,
        RowState::Missing if row.on_at.is_some() || !list.is_empty() => GapKind::HookMissing,
        // Only a miss that is `rules only` says the full hook was due: a
        // miss from before the install, or a failure outside a served
        // scope, is another gap's.
        RowState::RulesOnly
            if list.iter().any(|e| {
                e.miss
                    .as_ref()
                    .is_some_and(|m| m.reason == Reason::RulesOnly)
            }) =>
        {
            GapKind::RulesOnly
        }
        _ => return None,
    };
    let folder = row
        .dir
        .as_deref()
        .map(|d| hooks::shorten(d, ctx.user_home.as_deref()))
        .unwrap_or_default();
    let kind = if !row.installable && kind == GapKind::HookMissing {
        GapKind::FolderOnly
    } else {
        kind
    };
    let (sentence, menu, mut fix) = hooks::gap_texts(kind, label, row.agent, &folder, n);
    let mut command = Some(install_command(row.agent));
    if !row.installable {
        // No flag reaches a folder only sessions name: the fix runs in a
        // shell that sets `CLAUDE_CONFIG_DIR`.
        fix = hooks::gap_texts(GapKind::FolderOnly, label, row.agent, &folder, n).2;
        command = None;
    }
    let mut gap = open(row, OpenKind::HookMissing, None, (sentence, menu, fix));
    gap.command = command;
    Some(gap)
}

/// "Hooked, not read": the fallback's gap for a hooked row, as it is.
fn not_read(row: &Row, found: Option<&HookGap>) -> Option<Open> {
    let g = found?;
    let mut gap = open(
        row,
        OpenKind::HookedNotRead,
        None,
        (g.sentence.clone(), g.menu.clone(), g.fix.clone()),
    );
    gap.command = g.command.clone();
    Some(gap)
}

/// "Sessions missed since the install": the row's two newest eligible
/// sessions are both misses with a reason that isn't `hooks off` or `no hook
/// installed`, and either the row has no `on` time or both began after it.
fn missed_since_install(
    ctx: &Context,
    row: &Row,
    label: &str,
    list: &[Entry],
    n: usize,
) -> Option<Open> {
    let newest = list.get(..2)?;
    let both = newest
        .iter()
        .all(|e| counts_toward_a_gap(e).is_some() && row.on_at.is_none_or(|on| e.started > on));
    if !both {
        return None;
    }
    let miss = counts_toward_a_gap(&newest[0])?;
    Some(sessions_gap(
        ctx,
        row,
        label,
        n,
        OpenKind::MissedSinceInstall,
        miss,
    ))
}

/// "Sessions keep missing": among the row's last 10 eligible sessions (after
/// its `on` time, when it has one), at least 3 are misses that aren't `hooks
/// off` or `no hook installed`. It carries the most frequent of their
/// reasons, the most recent on a tie.
fn keep_missing(ctx: &Context, row: &Row, label: &str, list: &[Entry], n: usize) -> Option<Open> {
    let last: Vec<&Miss> = list
        .iter()
        .filter(|e| row.on_at.is_none_or(|on| e.started > on))
        .take(10)
        .filter_map(counts_toward_a_gap)
        .collect();
    if last.len() < 3 {
        return None;
    }
    // Newest first, so the first of a tie is the most recent.
    let mut order: Vec<Reason> = Vec::new();
    for m in &last {
        if !order.contains(&m.reason) {
            order.push(m.reason);
        }
    }
    let count = |r: Reason| last.iter().filter(|m| m.reason == r).count();
    let mut best = order[0];
    for r in &order {
        if count(*r) > count(best) {
            best = *r;
        }
    }
    let miss = last.iter().find(|m| m.reason == best)?;
    Some(sessions_gap(
        ctx,
        row,
        label,
        n,
        OpenKind::KeepMissing,
        miss,
    ))
}

fn sessions_gap(
    ctx: &Context,
    row: &Row,
    label: &str,
    n: usize,
    kind: OpenKind,
    miss: &Miss,
) -> Open {
    let sessions = if n == 1 { "session" } else { "sessions" };
    let (fix, command) = miss.reason.fix(ctx, row, miss.why.as_deref());
    let mut gap = open(
        row,
        kind,
        Some(miss.reason),
        (
            format!("{label}: {n} {sessions} missed, {}", miss.reason.gap_name()),
            format!("{label}: sessions miss their memory"),
            fix,
        ),
    );
    gap.command = command;
    gap
}
