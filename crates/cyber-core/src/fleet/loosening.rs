use super::records::{FleetKeyset, FleetLesson, FleetRule, FleetSettings, FleetStop, SettingsBody};
use super::Set;
use crate::org::common::Ulid;
use crate::org::record::AnyRecord;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LooseningKind {
    Deleted,
    ActionLowered,
    RuleEdited,
    StopEndsEarlier,
    StopRetargeted,
    BoundRaised,
    RemovalBoundRaised,
    OnStaleLowered,
    Lesson,
    KeySet,
    Foreign,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Class {
    Tightening,
    Loosening(LooseningKind),
}

pub fn classify(copy: &Set, record: &AnyRecord) -> Class {
    match record {
        AnyRecord::FleetRule(new) => rule(copy, new),
        AnyRecord::FleetLesson(new) => lesson(copy, new),
        AnyRecord::FleetStop(new) => stop(copy, new),
        AnyRecord::FleetSettings(new) => settings(copy, new),
        AnyRecord::FleetKeyset(new) => keyset(copy, new),
        _ => Class::Loosening(LooseningKind::Foreign),
    }
}

fn removal(copy: &Set, id: &Ulid) -> Class {
    if copy.live_record(id).is_some() {
        Class::Loosening(LooseningKind::Deleted)
    } else {
        Class::Tightening
    }
}

fn rule(copy: &Set, new: &FleetRule) -> Class {
    if new.deleted {
        return removal(copy, &new.id);
    }
    let Some(AnyRecord::FleetRule(old)) = copy.live_record(&new.id) else {
        return Class::Tightening;
    };
    let (o, n) = (&old.body, &new.body);
    let edited = o.pattern != n.pattern
        || o.command != n.command
        || o.args != n.args
        || o.unless != n.unless
        || o.repo != n.repo;
    if edited {
        Class::Loosening(LooseningKind::RuleEdited)
    } else if n.action < o.action {
        Class::Loosening(LooseningKind::ActionLowered)
    } else {
        Class::Tightening
    }
}

fn lesson(copy: &Set, new: &FleetLesson) -> Class {
    if new.deleted {
        return removal(copy, &new.id);
    }
    match copy.live_record(&new.id) {
        Some(AnyRecord::FleetLesson(old)) if old.body == new.body => Class::Tightening,
        _ => Class::Loosening(LooseningKind::Lesson),
    }
}

fn stop(copy: &Set, new: &FleetStop) -> Class {
    if new.deleted {
        return removal(copy, &new.id);
    }
    let Some(AnyRecord::FleetStop(old)) = copy.live_record(&new.id) else {
        return Class::Tightening;
    };
    if old.body.target != new.body.target {
        return Class::Loosening(LooseningKind::StopRetargeted);
    }
    let earlier = match (old.body.ends_at, new.body.ends_at) {
        (None, Some(_)) => true,
        (Some(old), Some(new)) => new < old,
        (_, None) => false,
    };
    if earlier {
        Class::Loosening(LooseningKind::StopEndsEarlier)
    } else {
        Class::Tightening
    }
}

fn settings(copy: &Set, new: &FleetSettings) -> Class {
    if new.deleted {
        return removal(copy, &new.id);
    }
    let mut bases: Vec<SettingsBody> = copy
        .live()
        .filter_map(|r| match r {
            AnyRecord::FleetSettings(old) => Some(old.body.clone()),
            _ => None,
        })
        .collect();
    if bases.is_empty() {
        bases.push(SettingsBody::default());
    }
    let n = &new.body;
    if bases.iter().any(|b| n.bound_secs > b.bound_secs) {
        Class::Loosening(LooseningKind::BoundRaised)
    } else if bases
        .iter()
        .any(|b| n.removal_bound_secs > b.removal_bound_secs)
    {
        Class::Loosening(LooseningKind::RemovalBoundRaised)
    } else if bases.iter().any(|b| n.on_stale < b.on_stale) {
        Class::Loosening(LooseningKind::OnStaleLowered)
    } else {
        Class::Tightening
    }
}

fn keyset(copy: &Set, new: &FleetKeyset) -> Class {
    if new.deleted {
        return removal(copy, &new.id);
    }
    let held = copy.live().find_map(|r| match r {
        AnyRecord::FleetKeyset(old) => Some(old),
        _ => None,
    });
    match held {
        Some(old) if old.body != new.body => Class::Loosening(LooseningKind::KeySet),
        _ => Class::Tightening,
    }
}
