//! `Backend` thật: chuyển lời gọi của giao diện sang `LiveCore`.

use std::sync::Arc;

use futures::channel::mpsc::UnboundedReceiver;
use peatools_core::config::Theme;
use peatools_core::system;

use crate::domain::{Appearance, Lang};
use crate::services::{Backend, LoginError, Preferences, Snapshot, SyncOutcome};

use super::{LiveCore, core_lang, domain_lang, lock};

pub struct LiveBackend {
    core: Arc<LiveCore>,
}

impl LiveBackend {
    pub fn new(core: Arc<LiveCore>) -> Self {
        Self { core }
    }
}

impl Backend for LiveBackend {
    fn preferences(&self) -> Preferences {
        let session = self.core.session();
        Preferences {
            lang: domain_lang(session.lang()),
            appearance: match session.theme() {
                Theme::Dark => Appearance::Dark,
                Theme::Light => Appearance::Light,
            },
            minimize_to_tray: session.min_to_tray(),
            saved_email: session.saved_user().to_string(),
        }
    }

    fn snapshot(&self) -> Snapshot {
        self.core.snapshot()
    }

    fn has_saved_login(&self) -> bool {
        self.core.session().autologin_request().is_some()
    }

    fn login(&self, email: &str, password: &str, remember: bool) -> Result<(), LoginError> {
        self.core.login(email, password, remember)
    }

    fn resume_login(&self) -> Result<(), LoginError> {
        self.core.resume_login()
    }

    fn logout(&self) {
        self.core.session().logout();
    }

    fn sync(&self) -> SyncOutcome {
        self.core.sync()
    }

    fn set_lang(&self, lang: Lang) {
        let lang = core_lang(lang);
        let report = self.core.session().set_lang(lang);
        if report {
            let token = self.core.session().token().to_owned();
            let service = self.core.service.clone();
            // Báo lên server ở luồng riêng; lỗi mạng thì bỏ qua (như bản cũ).
            std::thread::spawn(move || {
                let _ = service.report_language(&token, lang);
            });
        }
    }

    fn set_appearance(&self, appearance: Appearance) {
        let theme = match appearance {
            Appearance::Dark => Theme::Dark,
            Appearance::Light => Theme::Light,
        };
        let mut session = self.core.session();
        if session.theme() != theme {
            session.toggle_theme();
        }
    }

    fn set_minimize_to_tray(&self, enabled: bool) {
        self.core.session().set_min_to_tray(enabled);
    }

    fn autostart_enabled(&self) -> bool {
        system::autostart_enabled()
    }

    fn set_autostart(&self, enabled: bool) -> Result<(), String> {
        system::set_autostart(enabled)
    }

    fn changes(&self) -> Option<UnboundedReceiver<()>> {
        lock(&self.core.changes_rx).take()
    }
}
