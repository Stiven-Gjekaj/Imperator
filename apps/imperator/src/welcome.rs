//! The questions of the first start.

use slint::ComponentHandle;

use crate::app::{App, with};
use crate::rating::level_text;
use crate::ui;

/// The first level for an answer. `None` is a rating that is not a number or
/// that is out of the limits.
fn first_level(skill: i32, rating: &str) -> Option<u16> {
    match skill {
        0 => rating
            .trim()
            .parse()
            .ok()
            .filter(|rating| (400..=3000).contains(rating)),
        1 => Some(1100),
        _ => Some(500),
    }
}

impl App {
    pub fn connect_welcome(&self) {
        let data = self.window.global::<ui::WelcomeData>();
        data.on_changed(|| with(|app| app.show_first_level()));
        data.on_done(|| with(|app| app.welcome_done()));
        let prefs = self.prefs.borrow().clone();
        data.set_name(prefs.name.into());
        data.set_search_update(prefs.net_update);
        data.set_open(!prefs.welcomed);
        self.show_first_level();
    }

    fn show_first_level(&self) {
        let data = self.window.global::<ui::WelcomeData>();
        let level = first_level(data.get_skill(), &data.get_rating());
        // An empty field is not a fault before the person writes.
        data.set_wrong(level.is_none());
        data.set_level(level.map_or("?".into(), |level| level_text(level).into()));
    }

    fn welcome_done(&self) {
        let data = self.window.global::<ui::WelcomeData>();
        let skill = data.get_skill();
        let Some(level) = first_level(skill, &data.get_rating()) else {
            return;
        };
        self.choose(|prefs| {
            prefs.welcomed = true;
            prefs.name = data.get_name().trim().to_string();
            prefs.rating = if skill == 0 { level } else { 0 };
            prefs.level = level;
            prefs.adaptive = true;
            prefs.net_update = data.get_search_update();
        });
        let setup = self.window.global::<ui::SetupData>();
        setup.set_level(level.into());
        setup.set_adaptive(true);
        self.show_level();
        data.set_open(false);
        self.window.invoke_focus_board();
        self.search_update(false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_answer_gives_a_level() {
        assert_eq!(first_level(0, " 1730 "), Some(1730));
        assert_eq!(first_level(0, ""), None);
        assert_eq!(first_level(0, "90000"), None);
        assert_eq!(first_level(0, "strong"), None);
        assert!(first_level(2, "") < first_level(1, "junk"));
    }
}
