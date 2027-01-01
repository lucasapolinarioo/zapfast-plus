//! The lock screen: everything the app lock hides is left undrawn, and the
//! window shows only this card.

use egui::{Align, Key, Layout, Modifiers};

use crate::app::App;
use crate::app_lock::{Forgetting, LockMethod};
use crate::i18n::gettext;
use crate::model::Action;
use crate::theme;

/// The password field, which takes the keyboard as the screen appears.
pub const PASSWORD_ID: &str = "app-lock-password";

/// The PIN keypad focus id.
pub const PIN_ID: &str = "app-lock-pin";

/// The 3x3 pattern grid focus id.
pub const PATTERN_ID: &str = "app-lock-pattern";

pub fn show(app: &mut App, ui: &mut egui::Ui) {
    keys(app, ui.ctx());
    let method = app.settings.app_lock_method;
    app.app_lock.set_method(method);
    let tagline = gettext(app.locale, "ZapFast Plus is locked");
    super::login::card(app, ui, "lock", &tagline, |app, ui| {
        match app.app_lock.forgetting {
            Forgetting::No => unlock_body(app, ui, method),
            Forgetting::Confirming => confirm_unlink(app, ui, method),
            Forgetting::Unlinking => {
                let label = gettext(app.locale, "Unlinking this computer…");
                super::login::busy(ui, app.palette.accent, &label);
            }
        }
    });
}

/// Only quitting and closing the window work while locked; every other
/// shortcut would reach what the lock hides.
fn keys(app: &mut App, ctx: &egui::Context) {
    let confirming = app.app_lock.forgetting == Forgetting::Confirming;
    ctx.input_mut(|input| {
        if super::keys::take_quit(input) {
            app.actions.push(Action::Quit);
        }
        if input.consume_key(Modifiers::COMMAND, Key::W) {
            app.actions.push(Action::CloseWindow);
        }
        if confirming && input.consume_key(Modifiers::NONE, Key::Escape) {
            app.actions.push(Action::ForgotAppPassword(false));
        }
    });
}

fn unlock_body(app: &mut App, ui: &mut egui::Ui, method: LockMethod) {
    let palette = app.palette;
    let locale = app.locale;
    let checking = app.app_lock.checking();
    let mut submit = false;

    match method {
        LockMethod::Password => {
            theme::paragraph(
                ui,
                gettext(locale, "Enter your password to unlock."),
                theme::regular(13.5),
                palette.secondary,
            );
            let id = egui::Id::unique(PASSWORD_ID);
            // TextEdit surrenders focus on Enter; take the key before drawing it.
            submit |= ui.memory(|memory| memory.has_focus(id))
                && ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Enter));
            let field = ui.add_enabled(
                !checking,
                egui::TextEdit::singleline(&mut app.app_lock.entry)
                    .id(id)
                    .password(true)
                    .hint_text(gettext(locale, "Password"))
                    .desired_width(f32::INFINITY),
            );
            if ui.memory(|memory| memory.focused().is_none()) && !checking {
                field.request_focus();
            }
        }
        LockMethod::Pin => {
            theme::paragraph(
                ui,
                gettext(locale, "Enter your PIN to unlock."),
                theme::regular(13.5),
                palette.secondary,
            );
            let pad = super::lock_widgets::show_pin_pad(
                ui,
                &palette,
                locale,
                egui::Id::unique(PIN_ID),
                &mut app.app_lock.entry,
                !checking,
                app.app_lock.wrong,
            );
            submit |= pad.submitted;
        }
        LockMethod::Pattern => {
            theme::paragraph(
                ui,
                gettext(locale, "Draw your pattern to unlock."),
                theme::regular(13.5),
                palette.secondary,
            );
            let pattern = super::lock_widgets::show_pattern_grid_localized(
                ui,
                &palette,
                locale,
                egui::Id::unique(PATTERN_ID),
                &mut app.app_lock.pattern_nodes,
                !checking,
                app.app_lock.wrong,
            );
            submit |= pattern.completed;
        }
    }

    if let Some(wait) = app.app_lock.wait_left() {
        let seconds = wait.as_secs_f32().ceil().max(1.0) as u64;
        let wait_template = match method {
            LockMethod::Password => gettext(
                locale,
                "Too many wrong passwords. Try again in {seconds} s.",
            ),
            LockMethod::Pin | LockMethod::Pattern => {
                gettext(locale, "Too many wrong attempts. Try again in {seconds} s.")
            }
        };
        let text = wait_template.replace("{seconds}", &seconds.to_string());
        theme::paragraph(ui, text, theme::regular(13.0), palette.danger);
        ui.ctx()
            .request_repaint_after(wait.min(std::time::Duration::from_millis(250)));
    } else if app.app_lock.wrong {
        let wrong_text = match method {
            LockMethod::Password => gettext(locale, "Wrong password. Try again."),
            LockMethod::Pin => gettext(locale, "Wrong PIN. Try again."),
            LockMethod::Pattern => gettext(locale, "Wrong pattern. Try again."),
        };
        theme::paragraph(ui, wrong_text, theme::regular(13.0), palette.danger);
    }

    ui.add_space(4.0);
    let ready = app.app_lock.can_try_with(method);
    if checking {
        theme::spinner(ui, 20.0, palette.accent);
    } else {
        submit |= ui
            .add_enabled_ui(ready, |ui| {
                theme::pill_button(ui, &palette, &gettext(locale, "Unlock"), true)
            })
            .inner
            .clicked();
    }
    if submit && ready {
        app.actions.push(Action::UnlockApp);
    }
    ui.add_space(10.0);
    let forgot_label = match method {
        LockMethod::Password => gettext(locale, "Forgot password? Unlink this computer"),
        LockMethod::Pin => gettext(locale, "Forgot PIN? Unlink this computer"),
        LockMethod::Pattern => gettext(locale, "Forgot pattern? Unlink this computer"),
    };
    if theme::link(ui, forgot_label, theme::regular(13.0), palette.accent).clicked() {
        app.actions.push(Action::ForgotAppPassword(true));
    }
}

fn confirm_unlink(app: &mut App, ui: &mut egui::Ui, method: LockMethod) {
    let palette = app.palette;
    let locale = app.locale;
    theme::text(
        ui,
        gettext(locale, "Unlink this computer?"),
        theme::semibold(16.0),
        palette.text,
    );
    let explanation = match method {
        LockMethod::Password => gettext(
            locale,
            "Without the password, the only way back in is to unlink. This removes the device from WhatsApp, deletes the chats stored here, and turns the app lock off. You can link again with a new code.",
        ),
        LockMethod::Pin => gettext(
            locale,
            "Without the PIN, the only way back in is to unlink. This removes the device from WhatsApp, deletes the chats stored here, and turns the app lock off. You can link again with a new code.",
        ),
        LockMethod::Pattern => gettext(
            locale,
            "Without the pattern, the only way back in is to unlink. This removes the device from WhatsApp, deletes the chats stored here, and turns the app lock off. You can link again with a new code.",
        ),
    };
    theme::paragraph(ui, explanation, theme::regular(13.5), palette.text);
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if super::dialogs::danger_button(ui, app, &gettext(locale, "Unlink")).clicked() {
                app.actions.push(Action::UnlinkLockedApp);
            }
            if theme::pill_button(ui, &palette, &gettext(locale, "Cancel"), false).clicked() {
                app.actions.push(Action::ForgotAppPassword(false));
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs the lock screen's keys on one Q press.
    fn press_q(modifiers: Modifiers) -> (Vec<Action>, bool) {
        let root = tempfile::tempdir().unwrap();
        let mut app = App::headless(
            crate::paths::AppDirs::under(root.path()),
            crate::settings::Settings::default(),
        )
        .0;
        let ctx = egui::Context::default();
        let mut survived = false;
        let mut output = ctx.run_ui(
            egui::RawInput {
                events: vec![egui::Event::Key {
                    key: Key::Q,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers,
                }],
                ..Default::default()
            },
            |ui| {
                keys(&mut app, ui.ctx());
                survived = ui.ctx().input(|input| {
                    input
                        .events
                        .iter()
                        .any(|event| matches!(event, egui::Event::Key { key: Key::Q, .. }))
                });
            },
        );
        output.textures_delta.clear();
        (std::mem::take(&mut app.actions), survived)
    }

    /// Ctrl+Q quits the locked app, but Ctrl+Alt+Q / AltGr+Q stays for the
    /// password field.
    #[test]
    fn alt_q_types_in_the_password_but_ctrl_q_quits() {
        for command in [
            Modifiers::COMMAND,
            Modifiers::CTRL | Modifiers::COMMAND,
            Modifiers::MAC_CMD | Modifiers::COMMAND,
        ] {
            let (actions, survived) = press_q(command);
            assert!(actions.iter().any(|a| matches!(a, Action::Quit)));
            assert!(!survived);
            let (actions, survived) = press_q(command | Modifiers::ALT);
            assert!(!actions.iter().any(|a| matches!(a, Action::Quit)));
            assert!(survived);
        }
    }
}
