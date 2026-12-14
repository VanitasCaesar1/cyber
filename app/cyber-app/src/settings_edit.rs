use std::path::Path;
use std::sync::Arc;

use cyber_core::settings::{self, Op};
use rune::{Latest, TextEdit, Tx};

use crate::State;
use crate::login::{self, LoginItem, Status};
use crate::prefs::{Appearance, Preferences};
use crate::run;
use crate::ui::button::Switch;
use crate::ui::error::{AppError, ErrorCode};
use crate::ui::toast::Toast;

pub const CLOCK_SENTENCE: &str = "Use a 24-hour time, like 02:00.";
pub const MODEL_SENTENCE: &str = "Enter the command that runs the model, like claude -p.";
pub const SAVED_NOT_MOVED: &str = "Saved, but the job still runs at the old time.";

pub fn clock_valid(text: &str) -> bool {
    let Some((hour, minute)) = text.split_once(':') else {
        return false;
    };
    let two_digits = |part: &str| part.len() == 2 && part.bytes().all(|b| b.is_ascii_digit());
    two_digits(hour)
        && two_digits(minute)
        && hour.parse::<u8>().is_ok_and(|h| h < 24)
        && minute.parse::<u8>().is_ok_and(|m| m < 60)
}

pub fn sentence_of(raw: &str) -> String {
    let plain = crate::words::plain(raw.trim());
    let mut chars = plain.chars();
    let head: String = chars
        .next()
        .map(|c| c.to_uppercase().chain(chars).collect())
        .unwrap_or_default();
    if head.ends_with('.') {
        head
    } else {
        format!("{head}.")
    }
}

pub fn write_setting(home: &Path, key: &str, value: &str) -> Result<bool, String> {
    let plan = settings::plan(home, key, &Op::Set(value.to_owned()))
        .map_err(|e| sentence_of(&e.to_string()))?;
    settings::apply(&plan).map_err(|e| sentence_of(&e.to_string()))?;
    Ok(plan.changed)
}

#[derive(Default)]
pub struct Field {
    pub edit: TextEdit,
    pub loaded: String,
    pub error: Option<String>,
}

impl Field {
    pub fn typed(&self) -> String {
        self.edit.text.trim().to_owned()
    }

    pub fn take(&mut self, from_config: &str) {
        if self.edit.text == self.loaded {
            self.edit = TextEdit::new(from_config.to_owned());
        }
        self.loaded = from_config.to_owned();
    }
}

#[derive(Default)]
pub struct Fields {
    pub model: Field,
    pub dream: Field,
}

#[derive(Default)]
pub struct LoginRow {
    pub sw: Switch,
    pub status: Option<Status>,
}

pub struct LoginWrite {
    pub result: Result<(), String>,
    pub status: Status,
}

#[derive(Default)]
pub struct Schedule {
    pub failed: Option<String>,
}

pub struct Mac {
    pub prefs: Arc<dyn Preferences>,
    pub login: Arc<dyn LoginItem>,
}

impl Mac {
    pub fn this() -> Mac {
        Mac {
            prefs: Arc::new(crate::prefs::Defaults),
            login: Arc::new(login::MainApp),
        }
    }

    pub fn fake() -> Mac {
        Mac {
            prefs: Arc::new(crate::prefs::Memory::default()),
            login: Arc::new(login::Memory::new(Status::Off)),
        }
    }
}

pub type LoginLoader = Latest<LoginWrite>;

impl State {
    pub fn use_mac(&mut self, mac: Mac) {
        self.appearance = mac.prefs.appearance();
        self.menu_bar = mac.prefs.menu_bar();
        self.zoom = mac.prefs.zoom();
        self.sidebar_size = mac.prefs.sidebar_width();
        self.take_mac(mac);
        self.read_login_now();
    }

    pub fn take_mac(&mut self, mac: Mac) {
        self.prefs = mac.prefs;
        self.login_item = mac.login;
    }

    pub fn set_appearance(&mut self, appearance: Appearance, tx: &mut Tx) {
        self.appearance = appearance;
        self.prefs.set_appearance(appearance);
        if !self.home_view.reduce_motion.get() {
            tx.color_motion(rune::tok::motion::REFLOW);
        }
        tx.set_color_scheme(appearance.scheme());
    }

    pub fn read_login(&self) {
        if self.login_loader.is_pending() || self.login_status.is_pending() {
            return;
        }
        let item = self.login_item.clone();
        self.login_status.request(item, |item| item.status());
    }

    pub fn read_login_now(&mut self) {
        let status = self.login_item.status();
        self.show_login(status);
    }

    pub fn land_login_status(&mut self) -> bool {
        let Some(status) = self.login_status.take() else {
            return false;
        };
        if self.login_loader.is_pending() || self.login.sw.running() {
            return false;
        }
        let changed = self.login.status != Some(status);
        self.show_login(status);
        changed
    }

    fn show_login(&mut self, status: Status) {
        self.login.status = Some(status);
        self.login.sw.read(status.is_on());
    }

    pub fn press_login(&mut self) {
        if self.refuse() {
            return;
        }
        if let Some(next) = self.login.sw.press() {
            self.write_login(next);
        }
    }

    fn write_login(&self, on: bool) {
        let item = self.login_item.clone();
        self.login_loader.request((item, on), |(item, on)| {
            let result = item.set(on);
            LoginWrite {
                result,
                status: item.status(),
            }
        });
    }

    pub fn land_login(&mut self) -> bool {
        let Some(done) = self.login_loader.take() else {
            return false;
        };
        self.login.status = Some(done.status);
        match done.result {
            Ok(()) => match self.login.sw.done() {
                Some(next) => self.write_login(next),
                None => self.login.sw.read(done.status.is_on()),
            },
            Err(why) => {
                let error = AppError::new(ErrorCode::WriteFailed, why);
                self.login.sw.fail(error, |_| {});
            }
        }
        true
    }

    pub fn sync_fields(&mut self) {
        let Some((model, dream)) = self
            .home_data()
            .and_then(|d| d.settings())
            .map(|d| (d.model_command.clone(), d.dream_at.clone()))
        else {
            return;
        };
        self.fields.model.take(&model);
        self.fields.dream.take(&dream);
    }

    fn settings_refusal(&mut self) -> Option<String> {
        self.person.why_not_to("Changing a setting")
    }

    pub fn commit_model(&mut self) -> bool {
        let typed = self.fields.model.typed();
        if typed == self.fields.model.loaded {
            self.fields.model.error = None;
            return false;
        }
        if typed.is_empty() {
            self.fields.model.error = Some(MODEL_SENTENCE.to_owned());
            return false;
        }
        if let Some(why) = self.settings_refusal() {
            self.fields.model.error = Some(why);
            return false;
        }
        match write_setting(&self.home, "model_command", &typed) {
            Ok(_) => {
                self.fields.model.loaded = typed;
                self.fields.model.error = None;
                self.reload_after_write();
                true
            }
            Err(why) => {
                self.fields.model.error = Some(why);
                false
            }
        }
    }

    pub fn commit_dream(&mut self) -> bool {
        let typed = self.fields.dream.typed();
        if typed == self.fields.dream.loaded {
            self.fields.dream.error = None;
            return false;
        }
        if !clock_valid(&typed) {
            self.fields.dream.error = Some(CLOCK_SENTENCE.to_owned());
            return false;
        }
        if let Some(why) = self.settings_refusal() {
            self.fields.dream.error = Some(why);
            return false;
        }
        match write_setting(&self.home, "dream_at", &typed) {
            Ok(changed) => {
                self.fields.dream.loaded = typed;
                self.fields.dream.error = None;
                self.reload_after_write();
                if changed {
                    self.install_schedule();
                }
                true
            }
            Err(why) => {
                self.fields.dream.error = Some(why);
                false
            }
        }
    }

    pub fn install_schedule(&mut self) {
        self.schedule.failed = None;
        if !self.start_schedule_install() && !self.runner.is_running(run::Job::ScheduleInstall) {
            self.schedule.failed = Some("The schedule was not reinstalled.".to_owned());
        }
    }

    pub fn land_schedule(&mut self, outcome: &run::Outcome) {
        if outcome.succeeded {
            self.schedule.failed = None;
            self.toast(Toast::done("The schedule is installed"));
            return;
        }
        self.schedule.failed = Some(outcome.details());
        let here = self.section == crate::shell::Section::Settings
            && self.pane == crate::settings_view::Pane::Schedule;
        if !here {
            let error = AppError::new(
                ErrorCode::CommandFailed {
                    args: outcome.job.words(),
                    code: outcome.code,
                },
                outcome.details(),
            );
            self.toast(Toast::failure(error, None));
        }
    }
}
