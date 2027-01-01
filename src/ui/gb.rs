//! UI for all 30 GBWhatsApp-inspired settings, dialogs, and banners.

use egui::{Align, CornerRadius, Frame, Layout, Margin, Sense, Stroke, Vec2, vec2};

use crate::app::App;
use crate::emoji::EmojiStyle;
use crate::gb::{
    AppIconStyle, AutoReplyRule, CallBlockAction, ChatMediaVisibility, ChatPrivacyOverride,
    QuickReply, TRANSLATE_LANGS, VideoSendMode,
};
use crate::i18n::gettext;
use crate::model::{Action, ChatKind, Dialog, Page};
use crate::settings::WallpaperColor;
use crate::theme::{self, Icon};
use crate::voice::VoiceEffect;

use super::settings::{Section, Text, translated};
use super::widgets;

/// Appends the four GBWhatsApp-inspired sections into Settings (all searchable).
pub(super) fn append_sections(app: &App, out: &mut Vec<Section>) {
    out.push(privacy_section(app));
    out.push(productivity_section(app));
    out.push(media_status_section(app));
    out.push(interface_section(app));
}

fn view_once_mode_label(locale: crate::i18n::Locale, mode: crate::gb::ViewOnceMode) -> String {
    match mode {
        crate::gb::ViewOnceMode::Preserve => {
            gettext(locale, "Preserve (unlimited replay)").into_owned()
        }
        crate::gb::ViewOnceMode::StrictOnce => {
            gettext(locale, "View once only (strict)").into_owned()
        }
        crate::gb::ViewOnceMode::PhoneOnly => gettext(locale, "Phone only (disabled)").into_owned(),
    }
}

fn view_once_mode_hint(locale: crate::i18n::Locale, mode: crate::gb::ViewOnceMode) -> String {
    match mode {
        crate::gb::ViewOnceMode::Preserve => gettext(
            locale,
            "Decrypts and saves view-once photos, videos, and audio locally when media keys arrive, allowing unlimited replay and saving without sending an open receipt.",
        )
        .into_owned(),
        crate::gb::ViewOnceMode::StrictOnce => gettext(
            locale,
            "Opens view-once photos, videos, and audio once on desktop, hides save and copy actions, deletes the cached file after viewing, and sends an opened receipt unless receipts are suppressed.",
        )
        .into_owned(),
        crate::gb::ViewOnceMode::PhoneOnly => gettext(
            locale,
            "Shows a phone-only placeholder instead of decrypting incoming view-once media on desktop.",
        )
        .into_owned(),
    }
}

fn gb_switch(
    ui: &mut egui::Ui,
    app: &mut App,
    get: fn(&crate::gb::GbSettings) -> bool,
    set: fn(&mut crate::gb::GbSettings, bool),
) {
    let mut val = get(&app.settings.gb);
    let resp = widgets::switch(ui, &mut val);
    theme::reveal_focus(&resp);
    if resp.changed() {
        set(&mut app.settings.gb, val);
        app.actions.push(Action::GbSyncSettings);
    }
}

/// 1..10: Privacidade e discrição.
fn privacy_section(app: &App) -> Section {
    let locale = app.locale;
    let palette = app.palette;
    let mut s = Section::new(translated(locale, "GB — Privacy & discretion"));

    // #4 Modo fantasma (master switch)
    s.row(
        gettext(locale, "Ghost mode").into_owned(),
        gettext(locale, "Freezes last seen, enables passive receipts (1 local tick), hides typing, pauses auto-replies, and blocks read, audio, status, and call receipts.").into_owned(),
        |ui, app| {
            let mut on = app.settings.gb.ghost_mode;
            let resp = widgets::switch(ui, &mut on);
            theme::reveal_focus(&resp);
            if resp.changed() {
                app.actions.push(Action::GbToggleGhostMode);
            }
        },
    );

    // #4b Sincronizar privacidade na conta no Modo Fantasma
    s.row(
        gettext(locale, "Sync account privacy in Ghost mode").into_owned(),
        gettext(locale, "Applies on WhatsApp servers: Last seen = Nobody (keeping exceptions), Online = Same as last seen, and Read receipts = Off, preventing Online, Last seen, blue tick, and Status view leaks from your linked phone. Restores previous values when disabled.").into_owned(),
        |ui, app| {
            gb_switch(
                ui,
                app,
                |g| g.ghost_sync_account_privacy,
                |g, v| g.ghost_sync_account_privacy = v,
            );
        },
    );

    // #1 Congelar visto por último
    s.row(
        gettext(locale, "Freeze last seen").into_owned(),
        gettext(
            locale,
            "Prevents ZapFast from announcing online presence while the app is open.",
        )
        .into_owned(),
        |ui, app| {
            gb_switch(
                ui,
                app,
                |g| g.freeze_last_seen,
                |g, v| g.freeze_last_seen = v,
            );
        },
    );

    // #2 Ocultar segundo visto (manter apenas 1 visto)
    s.row(
        gettext(locale, "Hide 2nd tick (1 tick)").into_owned(),
        gettext(locale, "ZapFast Plus sends only passive receipts (inactive) and blocks all local leaks (typing, read, played audio, status, and call receipts). Your linked primary phone still confirms delivery while online.").into_owned(),
        |ui, app| {
            gb_switch(
                ui,
                app,
                |g| g.hide_second_tick,
                |g, v| g.hide_second_tick = v,
            );
        },
    );

    // #3 Confirmação de leitura somente após responder
    s.row(
        gettext(locale, "Read receipts only after replying").into_owned(),
        gettext(locale, "Holds blue ticks when opening a chat and only sends the receipt once you reply in that conversation.").into_owned(),
        |ui, app| {
            gb_switch(
                ui,
                app,
                |g| g.read_receipts_on_reply,
                |g, v| g.read_receipts_on_reply = v,
            );
        },
    );

    // #5 Anti-apagar mensagens
    s.row(
        gettext(locale, "Anti-delete messages").into_owned(),
        gettext(locale, "Keeps the original content locally when the sender deletes a message for everyone, showing a notice in the bubble.").into_owned(),
        |ui, app| {
            gb_switch(
                ui,
                app,
                |g| g.anti_delete_messages,
                |g, v| g.anti_delete_messages = v,
            );
        },
    );

    // #6 Anti-apagar status
    s.row(
        gettext(locale, "Anti-delete statuses").into_owned(),
        gettext(
            locale,
            "Keeps captured statuses saved locally even when the contact deletes them later.",
        )
        .into_owned(),
        |ui, app| {
            gb_switch(
                ui,
                app,
                |g| g.anti_delete_status,
                |g, v| g.anti_delete_status = v,
            );
        },
    );

    let current_vo_mode = app.settings.gb.effective_view_once_mode();
    s.row(
        gettext(locale, "View-once media handling").into_owned(),
        gettext(locale, "Choose how incoming view-once photos, videos, and audio are handled on desktop: preserve for unlimited replay, open once strictly without saving, or leave on your phone.").into_owned(),
        move |ui, app| {
            let current = app.settings.gb.effective_view_once_mode();
            let selected = view_once_mode_label(locale, current);
            egui::ComboBox::from_id_salt("gb-view-once-mode")
                .selected_text(selected)
                .width(210.0)
                .show_ui(ui, |ui| {
                    for mode in crate::gb::ViewOnceMode::ALL {
                        let resp = ui
                            .selectable_label(current == mode, view_once_mode_label(locale, mode))
                            .on_hover_text(view_once_mode_hint(locale, mode));
                        if resp.clicked() && current != mode {
                            app.settings.gb.set_view_once_mode(mode);
                            app.actions.push(Action::GbSyncSettings);
                        }
                    }
                });
        },
    );

    if current_vo_mode == crate::gb::ViewOnceMode::Preserve {
        s.row(
            gettext(locale, "Hide preview until clicked (view-once)").into_owned(),
            gettext(locale, "Shows preserved view-once media as a discreet card until you click to reveal it, with an option to hide it again.").into_owned(),
            |ui, app| {
                gb_switch(
                    ui,
                    app,
                    |g| g.view_once_reveal_on_click,
                    |g, v| g.view_once_reveal_on_click = v,
                );
            },
        );
    }

    let linked = app.is_linked();
    let android_pairing_on = app.settings.gb.view_once_android_pairing;
    s.row(
        gettext(locale, "View-once compatible pairing (mobile mode)").into_owned(),
        gettext(locale, "Sets a mobile profile (Android, iOS, or Business) during registration so WhatsApp delivers live view-once media keys. Requires unlinking and scanning the QR code again.").into_owned(),
        move |ui, app| {
            gb_switch(
                ui,
                app,
                |g| g.view_once_android_pairing,
                |g, v| g.view_once_android_pairing = v,
            );
            if linked {
                ui.add_space(6.0);
                if theme::soft_button(
                    ui,
                    &palette,
                    Some(Icon::Smartphone),
                    &gettext(app.locale, "Unlink to re-pair…"),
                    false,
                )
                .clicked()
                {
                    app.actions.push(Action::ShowDialog(Dialog::ConfirmUnlink));
                }
            }
        },
    );

    if android_pairing_on {
        s.row(
            gettext(locale, "Pairing profile (view-once)").into_owned(),
            gettext(locale, "Choose the registration profile used when generating a new QR code. Changing it after pairing requires unlinking and re-pairing.").into_owned(),
            move |ui, app| {
                let current = app.settings.gb.effective_view_once_pairing_profile();
                egui::ComboBox::from_id_salt("gb-view-once-pairing-profile")
                    .selected_text(current.label())
                    .width(180.0)
                    .show_ui(ui, |ui| {
                        for profile in crate::gb::ViewOncePairingProfile::ALL {
                            let resp = ui
                                .selectable_label(current == profile, profile.label())
                                .on_hover_text(gettext(locale, profile.hint()));
                            if resp.clicked() && current != profile {
                                app.settings.gb.set_view_once_pairing_profile(profile);
                                app.actions.push(Action::GbSyncSettings);
                            }
                        }
                    });
            },
        );
    }

    // #7 Visualizar status anonimamente
    s.row(
        gettext(locale, "View statuses anonymously").into_owned(),
        gettext(
            locale,
            "Does not send a view receipt when opening statuses in ZapFast's viewer.",
        )
        .into_owned(),
        |ui, app| {
            gb_switch(
                ui,
                app,
                |g| g.anonymous_status_view,
                |g, v| g.anonymous_status_view = v,
            );
        },
    );

    // #8 Modo privacidade de tela (blur)
    s.row(
        gettext(locale, "Screen privacy mode").into_owned(),
        gettext(locale, "Hides the selected details in the chat list, revealing them only on hover (Ctrl+Shift+B).").into_owned(),
        |ui, app| {
            let mut on = app.settings.gb.privacy_blur_mode;
            let resp = widgets::switch(ui, &mut on);
            theme::reveal_focus(&resp);
            if resp.changed() {
                app.actions.push(Action::GbTogglePrivacyBlur);
            }
        },
    );

    s.row(
        gettext(locale, "Hide contact and group names").into_owned(),
        gettext(locale, "Reveal chat names when hovering over a chat.").into_owned(),
        |ui, app| {
            gb_switch(
                ui,
                app,
                |g| g.privacy_blur_names,
                |g, v| g.privacy_blur_names = v,
            );
        },
    );

    s.row(
        gettext(locale, "Hide contact and group avatars").into_owned(),
        gettext(locale, "Reveal profile pictures when hovering over a chat.").into_owned(),
        |ui, app| {
            gb_switch(
                ui,
                app,
                |g| g.privacy_blur_avatars,
                |g, v| g.privacy_blur_avatars = v,
            );
        },
    );

    s.row(
        gettext(locale, "Hide message previews").into_owned(),
        gettext(locale, "Reveal message previews when hovering over a chat.").into_owned(),
        |ui, app| {
            gb_switch(
                ui,
                app,
                |g| g.privacy_blur_previews,
                |g, v| g.privacy_blur_previews = v,
            );
        },
    );

    s.row(
        gettext(locale, "Also blur message text in privacy mode").into_owned(),
        gettext(
            locale,
            "Keeps message contents blurred until you hover over the bubble.",
        )
        .into_owned(),
        |ui, app| {
            gb_switch(
                ui,
                app,
                |g| g.privacy_blur_messages,
                |g, v| g.privacy_blur_messages = v,
            );
        },
    );

    // DND: Do Not Disturb mode
    s.row(
        translated(locale, "Do Not Disturb mode (DND)"),
        translated(
            locale,
            "Pauses the WhatsApp connection inside ZapFast Plus and silences notifications without disconnecting your device from the internet.",
        ),
        |ui, app| {
            let mut on = app.settings.gb.dnd_mode;
            let resp = widgets::switch(ui, &mut on);
            theme::reveal_focus(&resp);
            if resp.changed() {
                app.actions.push(Action::GbToggleDnd);
            }
        },
    );

    // #13 Always Online
    s.row(
        translated(locale, "Always online"),
        translated(
            locale,
            "Keeps your account appearing online while ZapFast Plus is connected. Enabling this automatically turns off Ghost mode and Freeze last seen.",
        ),
        |ui, app| {
            let mut on = app.settings.gb.always_online;
            let resp = widgets::switch(ui, &mut on);
            theme::reveal_focus(&resp);
            if resp.changed() {
                app.settings.gb.always_online = on;
                if on {
                    if app.settings.gb.ghost_mode {
                        app.actions.push(Action::GbToggleGhostMode);
                    }
                    app.settings.gb.freeze_last_seen = false;
                }
                app.actions.push(Action::GbSyncSettings);
            }
        },
    );

    // #61 Notification protection
    s.row(
        translated(locale, "Hide sender in notifications"),
        translated(
            locale,
            "Replaces contact and group names and hides avatars in desktop notifications.",
        ),
        |ui, app| {
            gb_switch(
                ui,
                app,
                |g| g.notify_hide_sender,
                |g, v| g.notify_hide_sender = v,
            );
        },
    );
    s.row(
        translated(locale, "Hide message preview in notifications"),
        translated(
            locale,
            "Hides the message text body in desktop notifications while keeping alerts active.",
        ),
        |ui, app| {
            gb_switch(
                ui,
                app,
                |g| g.notify_hide_preview,
                |g, v| g.notify_hide_preview = v,
            );
        },
    );
    s.row(
        translated(locale, "Hide caller in call notifications"),
        translated(
            locale,
            "Hides the caller's name in incoming voice and video call alerts.",
        ),
        |ui, app| {
            gb_switch(
                ui,
                app,
                |g| g.notify_hide_caller,
                |g, v| g.notify_hide_caller = v,
            );
        },
    );

    // #9 & #10 Per-contact / Per-group privacy
    let custom_privacy_count = app.settings.gb.chat_privacy.len();
    s.row(
        translated(locale, "Per-contact & per-group privacy"),
        gettext(
            locale,
            "{count} chat(s) with custom privacy overrides (blue ticks, 2nd tick, typing, status views, view-once, or group ghost mode).",
        )
        .replace("{count}", &custom_privacy_count.to_string()),
        move |ui, app| {
            let enabled = app.open_chat.is_some();
            ui.add_enabled_ui(enabled, |ui| {
                if theme::soft_button(
                    ui,
                    &palette,
                    Some(Icon::Shield),
                    &gettext(app.locale, "Configure open chat…"),
                    false,
                )
                .clicked()
                    && let Some(chat) = app.open_chat.clone()
                {
                    app.actions.push(Action::GbOpenChatPrivacy(chat));
                }
            });
        },
    );

    // #11 Call blocker
    let blocked_call_count = app.settings.gb.blocked_callers.len();
    let unknown_status = if app.settings.gb.block_unknown_callers {
        gettext(locale, "blocking unknown callers")
    } else {
        gettext(locale, "allowing unknown callers")
    };
    s.row(
        translated(locale, "Call blocker"),
        gettext(locale, "{count} per-contact call rule(s) • {unknown}.")
            .replace("{count}", &blocked_call_count.to_string())
            .replace("{unknown}", &unknown_status),
        move |ui, app| {
            if theme::soft_button(
                ui,
                &palette,
                Some(Icon::PhoneOff),
                &gettext(app.locale, "Manage call blocker…"),
                false,
            )
            .clicked()
            {
                app.actions.push(Action::ShowDialog(Dialog::GbCallBlocker));
            }
        },
    );

    // #55 & #57 App Lock & Locked Chats active method quick status
    let app_lock_status = if app.settings.app_lock_hash.is_some() {
        gettext(locale, "App lock: {method}").replace(
            "{method}",
            &gettext(locale, app.settings.app_lock_method.label()),
        )
    } else {
        gettext(locale, "App lock: Off").into_owned()
    };
    let chat_lock_status = if app.settings.chat_lock_code_hash.is_some() {
        gettext(locale, "Locked chats: {method}").replace(
            "{method}",
            &gettext(locale, app.settings.chat_lock_method.label()),
        )
    } else {
        gettext(locale, "Locked chats: Off").into_owned()
    };
    let auto_lock_label = app.settings.app_lock_after.label(app.locale).into_owned();
    s.row(
        translated(locale, "App lock & locked chats"),
        gettext(
            locale,
            "{app_lock} • {chat_lock} • Inactivity lock: {timeout}.",
        )
        .replace("{app_lock}", &app_lock_status)
        .replace("{chat_lock}", &chat_lock_status)
        .replace("{timeout}", &auto_lock_label),
        move |ui, app| {
            if theme::soft_button(
                ui,
                &palette,
                Some(Icon::Lock),
                &gettext(app.locale, "Lock now"),
                false,
            )
            .clicked()
            {
                if app.settings.app_lock_hash.is_some() {
                    app.actions.push(Action::LockApp);
                } else {
                    app.toast(gettext(
                        app.locale,
                        "Set a password, PIN, or pattern in Privacy > App lock to lock the app.",
                    ));
                }
            }
        },
    );

    s
}

/// 11..20: Mensagens e produtividade.
fn productivity_section(app: &App) -> Section {
    let locale = app.locale;
    let palette = app.palette;
    let mut s = Section::new(translated(locale, "GB — Messaging & productivity"));

    // #13 Mensagem rápida para número não salvo
    s.block(
        vec![
            Text::from(gettext(locale, "Quick message to unsaved number").into_owned()),
            Text::from("telefone numero"),
        ],
        move |ui, app| {
            theme::text(
                ui,
                gettext(app.locale, "Quick message to unsaved number"),
                theme::medium(13.5),
                palette.text,
            );
            theme::text(
                ui,
                gettext(
                    app.locale,
                    "Enter country + area + number (e.g. 5511999998888) and an optional message.",
                ),
                theme::regular(12.0),
                palette.secondary,
            );
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut app.gb.draft_phone)
                        .hint_text("5511999998888")
                        .desired_width(155.0)
                        .font(theme::regular(13.0))
                        .text_color(palette.text),
                );
                ui.add(
                    egui::TextEdit::singleline(&mut app.gb.draft_phone_msg)
                        .hint_text(gettext(app.locale, "Optional message…").as_ref())
                        .desired_width(210.0)
                        .font(theme::regular(13.0))
                        .text_color(palette.text),
                );
                if theme::pill_button(ui, &palette, &gettext(app.locale, "Open / Send"), true)
                    .clicked()
                {
                    let phone = std::mem::take(&mut app.gb.draft_phone);
                    let message = std::mem::take(&mut app.gb.draft_phone_msg);
                    app.actions.push(Action::GbSendToNumber { phone, message });
                }
            });
            ui.add_space(8.0);
        },
    );

    // #14 Transmissão / envio em massa
    s.row(
        gettext(locale, "Broadcast & bulk send").into_owned(),
        gettext(
            locale,
            "Select multiple chats at once and send the same message to all of them.",
        )
        .into_owned(),
        move |ui, app| {
            if theme::soft_button(
                ui,
                &palette,
                Some(Icon::Send),
                &gettext(app.locale, "Open broadcast…"),
                false,
            )
            .clicked()
            {
                app.actions.push(Action::ShowDialog(Dialog::GbBroadcast));
            }
        },
    );

    // #16 Tradutor integrado na bolha
    s.row(
        gettext(locale, "Built-in message translator").into_owned(),
        gettext(locale, "Adds a \"Translate\" button to each message menu and displays the translation inside the bubble.").into_owned(),
        |ui, app| {
            gb_switch(
                ui,
                app,
                |g| g.translator_enabled,
                |g, v| g.translator_enabled = v,
            );
        },
    );
    s.row(
        gettext(locale, "Translation target language").into_owned(),
        gettext(locale, "Language used by the built-in translator.").into_owned(),
        move |ui, app| {
            let current = app.settings.gb.translator_target_lang.clone();
            let current_label = TRANSLATE_LANGS
                .iter()
                .find(|(code, _)| *code == current)
                .map(|(_, label)| *label)
                .unwrap_or(&current);
            egui::ComboBox::from_id_salt("gb-translate-lang")
                .selected_text(current_label)
                .width(150.0)
                .show_ui(ui, |ui| {
                    for &(code, label) in TRANSLATE_LANGS {
                        if ui.selectable_label(current == code, label).clicked() {
                            app.settings.gb.translator_target_lang = code.to_owned();
                            app.actions.push(Action::GbSyncSettings);
                        }
                    }
                });
        },
    );

    // #17 Confirmação antes de enviar figurinha ou áudio
    s.row(
        gettext(locale, "Confirm before sending sticker").into_owned(),
        gettext(
            locale,
            "Asks for confirmation before sending stickers to prevent accidental sends.",
        )
        .into_owned(),
        |ui, app| {
            gb_switch(
                ui,
                app,
                |g| g.confirm_before_send_sticker,
                |g, v| g.confirm_before_send_sticker = v,
            );
        },
    );
    s.row(
        gettext(locale, "Confirm before sending voice note").into_owned(),
        gettext(
            locale,
            "Asks for confirmation after recording a voice note before sending.",
        )
        .into_owned(),
        |ui, app| {
            gb_switch(
                ui,
                app,
                |g| g.confirm_before_send_voice,
                |g, v| g.confirm_before_send_voice = v,
            );
        },
    );

    // #18 Desativar / confirmar chamadas acidentais
    s.row(
        gettext(locale, "Hide call buttons in header").into_owned(),
        gettext(
            locale,
            "Hides the voice and video call icons at the top of the chat.",
        )
        .into_owned(),
        |ui, app| {
            gb_switch(
                ui,
                app,
                |g| g.hide_call_buttons,
                |g, v| g.hide_call_buttons = v,
            );
        },
    );
    s.row(
        gettext(locale, "Confirm before starting call").into_owned(),
        gettext(
            locale,
            "Shows a confirmation prompt before placing a voice or video call.",
        )
        .into_owned(),
        |ui, app| {
            gb_switch(
                ui,
                app,
                |g| g.confirm_before_call,
                |g, v| g.confirm_before_call = v,
            );
        },
    );

    // #15 Modelos de respostas rápidas (/atalho)
    s.block(
        vec![
            Text::from(gettext(locale, "Quick replies").into_owned()),
            Text::from("atalhos templates /pix"),
        ],
        move |ui, app| {
            theme::text(
                ui,
                gettext(app.locale, "Quick reply templates (/shortcut)"),
                theme::medium(13.5),
                palette.text,
            );
            theme::text(
                ui,
                gettext(app.locale, "Type the shortcut followed by a space or send it directly in chat to expand automatically."),
                theme::regular(12.0),
                palette.secondary,
            );
            ui.add_space(4.0);
            let mut remove_idx = None;
            for (idx, qr) in app.settings.gb.quick_replies.iter().enumerate() {
                ui.horizontal(|ui| {
                    theme::text(ui, &qr.shortcut, theme::semibold(12.5), palette.accent);
                    theme::text(ui, "->", theme::regular(12.0), palette.dim);
                    theme::text(ui, &qr.text, theme::regular(12.5), palette.text);
                    if ui.small_button(gettext(app.locale, "Remove")).clicked() {
                        remove_idx = Some(idx);
                    }
                });
            }
            if let Some(idx) = remove_idx {
                app.settings.gb.quick_replies.remove(idx);
                app.actions.push(Action::GbSyncSettings);
            }
            ui.horizontal_wrapped(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut app.gb.draft_qr_shortcut)
                        .hint_text("/pix")
                        .desired_width(90.0)
                        .font(theme::regular(12.5))
                        .text_color(palette.text),
                );
                ui.add(
                    egui::TextEdit::singleline(&mut app.gb.draft_qr_text)
                        .hint_text(gettext(app.locale, "Quick reply text…").as_ref())
                        .desired_width(250.0)
                        .font(theme::regular(12.5))
                        .text_color(palette.text),
                );
                if theme::soft_button(ui, &palette, Some(Icon::Plus), &gettext(app.locale, "Add"), false).clicked()
                {
                    let mut sc = app.gb.draft_qr_shortcut.trim().to_owned();
                    let txt = app.gb.draft_qr_text.trim().to_owned();
                    if !sc.is_empty() && !txt.is_empty() {
                        if !sc.starts_with('/') {
                            sc.insert(0, '/');
                        }
                        app.settings
                            .gb
                            .quick_replies
                            .push(QuickReply { shortcut: sc, text: txt });
                        app.gb.draft_qr_shortcut.clear();
                        app.gb.draft_qr_text.clear();
                        app.actions.push(Action::GbSyncSettings);
                    }
                }
            });
            ui.add_space(8.0);
        },
    );

    // #12 Resposta automática por palavra-chave ou horário
    s.row(
        gettext(locale, "Keyword or schedule auto-reply").into_owned(),
        gettext(locale, "Automatically replies to incoming messages matching the rules below (5-minute cooldown per chat).").into_owned(),
        |ui, app| {
            gb_switch(
                ui,
                app,
                |g| g.auto_reply_enabled,
                |g, v| g.auto_reply_enabled = v,
            );
        },
    );
    s.block(
        vec![
            Text::from(gettext(locale, "Auto-reply rules").into_owned()),
            Text::from("auto reply horario palavra-chave"),
        ],
        move |ui, app| {
            let mut remove_id = None;
            let mut changed = false;
            for rule in &mut app.settings.gb.auto_reply_rules {
                ui.horizontal_wrapped(|ui| {
                    if ui.checkbox(&mut rule.enabled, "").changed() {
                        changed = true;
                    }
                    let kw = if rule.keyword.trim().is_empty() {
                        gettext(app.locale, "(any text)").into_owned()
                    } else {
                        format!("\"{}\"", rule.keyword)
                    };
                    let grp = if rule.allow_groups {
                        gettext(app.locale, "groups+private")
                    } else {
                        gettext(app.locale, "private")
                    };
                    theme::text(
                        ui,
                        format!(
                            "{kw} [{:02}h-{:02}h, {grp}] -> {}",
                            rule.start_hour, rule.end_hour, rule.reply
                        ),
                        theme::regular(12.5),
                        palette.text,
                    );
                    if ui.small_button(gettext(app.locale, "Remove")).clicked() {
                        remove_id = Some(rule.id);
                    }
                });
            }
            if let Some(id) = remove_id {
                app.settings.gb.auto_reply_rules.retain(|r| r.id != id);
                changed = true;
            }
            if changed {
                app.actions.push(Action::GbSyncSettings);
            }
            ui.horizontal_wrapped(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut app.gb.draft_ar_keyword)
                        .hint_text(gettext(app.locale, "Keyword (empty = all)").as_ref())
                        .desired_width(145.0)
                        .font(theme::regular(12.5))
                        .text_color(palette.text),
                );
                ui.add(
                    egui::TextEdit::singleline(&mut app.gb.draft_ar_reply)
                        .hint_text(gettext(app.locale, "Auto-reply text…").as_ref())
                        .desired_width(195.0)
                        .font(theme::regular(12.5))
                        .text_color(palette.text),
                );
            });
            ui.horizontal_wrapped(|ui| {
                theme::text(
                    ui,
                    gettext(app.locale, "Hours:"),
                    theme::regular(12.0),
                    palette.secondary,
                );
                ui.add(
                    egui::DragValue::new(&mut app.gb.draft_ar_start_hour)
                        .range(0..=23)
                        .suffix("h"),
                );
                theme::text(
                    ui,
                    gettext(app.locale, "to"),
                    theme::regular(12.0),
                    palette.secondary,
                );
                ui.add(
                    egui::DragValue::new(&mut app.gb.draft_ar_end_hour)
                        .range(1..=24)
                        .suffix("h"),
                );
                ui.checkbox(
                    &mut app.gb.draft_ar_groups,
                    gettext(app.locale, "Include groups").as_ref(),
                );
                if theme::soft_button(
                    ui,
                    &palette,
                    Some(Icon::Plus),
                    &gettext(app.locale, "Add rule"),
                    false,
                )
                .clicked()
                {
                    let reply = app.gb.draft_ar_reply.trim().to_owned();
                    if !reply.is_empty() {
                        let id = app.settings.gb.next_id();
                        app.settings.gb.auto_reply_rules.push(AutoReplyRule {
                            id,
                            enabled: true,
                            keyword: app.gb.draft_ar_keyword.trim().to_owned(),
                            reply,
                            start_hour: app.gb.draft_ar_start_hour,
                            end_hour: app.gb.draft_ar_end_hour,
                            allow_groups: app.gb.draft_ar_groups,
                        });
                        app.gb.draft_ar_keyword.clear();
                        app.gb.draft_ar_reply.clear();
                        app.actions.push(Action::GbSyncSettings);
                    }
                }
            });
            ui.add_space(8.0);
        },
    );

    // #11 Agendamento de mensagens + #20 Lembretes ativos
    s.block(
        vec![
            Text::from(gettext(locale, "Scheduled messages").into_owned()),
            Text::from("Lembretes agendadas"),
        ],
        move |ui, app| {
            theme::text(
                ui,
                gettext(app.locale, "Scheduled messages"),
                theme::medium(13.5),
                palette.text,
            );
            theme::text(
                ui,
                gettext(app.locale, "Sent automatically at the scheduled time while ZapFast is open (also available in the chat menu)."),
                theme::regular(12.0),
                palette.secondary,
            );
            let account_id = &app.account().id;
            let account_count = app.accounts.len();
            let scheduled: Vec<crate::gb::ScheduledMessage> = app
                .settings
                .gb
                .scheduled_messages
                .iter()
                .filter(|item| {
                    crate::gb::belongs_to_account(
                        item.account_id.as_ref(),
                        account_id,
                        account_count,
                    )
                })
                .cloned()
                .collect();
            if scheduled.is_empty() {
                theme::text(ui, gettext(app.locale, "No scheduled messages."), theme::regular(12.0), palette.dim);
            } else {
                let mut cancel_id = None;
                for item in &scheduled {
                    ui.horizontal(|ui| {
                        theme::text(
                            ui,
                            format!(
                                "{} • {} • {}",
                                crate::gb::format_local_short(item.send_at),
                                item.chat_label,
                                item.text
                            ),
                            theme::regular(12.5),
                            palette.text,
                        );
                        if ui.small_button(gettext(app.locale, "Cancel")).clicked() {
                            cancel_id = Some(item.id);
                        }
                    });
                }
                if let Some(id) = cancel_id {
                    app.settings.gb.scheduled_messages.retain(|m| m.id != id);
                    app.actions.push(Action::GbSyncSettings);
                }
            }
            if let Some(open) = app.open_chat.clone()
                && theme::soft_button(
                    ui,
                    &palette,
                    Some(Icon::Clock),
                    &gettext(app.locale, "Schedule in open chat…"),
                    false,
                )
                .clicked()
            {
                app.actions
                    .push(Action::ShowDialog(Dialog::GbScheduleMessage(open)));
            }

            ui.add_space(6.0);
            theme::text(
                ui,
                gettext(app.locale, "Message reminders"),
                theme::medium(13.5),
                palette.text,
            );
            theme::text(
                ui,
                gettext(app.locale, "Right-click any message to create a reminder (15 min, 1 hour, or tomorrow)."),
                theme::regular(12.0),
                palette.secondary,
            );
            let account_id = &app.account().id;
            let account_count = app.accounts.len();
            let reminders: Vec<crate::gb::MessageReminder> = app
                .settings
                .gb
                .reminders
                .iter()
                .filter(|rem| {
                    crate::gb::belongs_to_account(
                        rem.account_id.as_ref(),
                        account_id,
                        account_count,
                    )
                })
                .cloned()
                .collect();
            if reminders.is_empty() {
                theme::text(ui, gettext(app.locale, "No pending reminders."), theme::regular(12.0), palette.dim);
            } else {
                let mut cancel_rem = None;
                for rem in &reminders {
                    ui.horizontal(|ui| {
                        theme::text(
                            ui,
                            format!(
                                "{} • {}: {}",
                                crate::gb::format_local_short(rem.remind_at),
                                rem.chat_label,
                                rem.preview
                            ),
                            theme::regular(12.5),
                            palette.text,
                        );
                        if ui.small_button(gettext(app.locale, "Remove")).clicked() {
                            cancel_rem = Some(rem.id);
                        }
                    });
                }
                if let Some(id) = cancel_rem {
                    app.settings.gb.reminders.retain(|r| r.id != id);
                    app.actions.push(Action::GbSyncSettings);
                }
            }
            ui.add_space(8.0);
        },
    );

    // #20 Forward without "Forwarded" tag
    s.row(
        translated(locale, "Forward without tag"),
        translated(
            locale,
            "Strips the \"Forwarded\" label by default when forwarding messages (also toggleable per forward).",
        ),
        |ui, app| {
            gb_switch(
                ui,
                app,
                |g| g.strip_forward_tag,
                |g, v| g.strip_forward_tag = v,
            );
        },
    );

    // #20b Forward audio as recorded voice note
    s.row(
        translated(locale, "Forward audio as recorded voice note"),
        translated(
            locale,
            "Re-encodes forwarded audio files as freshly recorded voice notes by default.",
        ),
        |ui, app| {
            gb_switch(
                ui,
                app,
                |g| g.forward_audio_as_voice,
                |g, v| g.forward_audio_as_voice = v,
            );
        },
    );

    // #26 Integrated browser
    s.row(
        translated(locale, "Integrated browser"),
        translated(
            locale,
            "Opens HTTP/HTTPS message links inside ZapFast Plus's built-in reader instead of your external web browser.",
        ),
        |ui, app| {
            gb_switch(
                ui,
                app,
                |g| g.integrated_browser,
                |g, v| g.integrated_browser = v,
            );
        },
    );

    // #25 Selective message cleanup
    s.row(
        translated(locale, "Selective message cleanup"),
        translated(
            locale,
            "Preview and delete archived messages and cached media by chat, media type, or age.",
        ),
        move |ui, app| {
            if theme::soft_button(
                ui,
                &palette,
                Some(Icon::Eraser),
                &gettext(app.locale, "Open cleanup…"),
                false,
            )
            .clicked()
            {
                app.actions
                    .push(Action::ShowDialog(Dialog::GbSelectiveCleanup));
            }
        },
    );

    // #75 Local backup & restore
    s.row(
        translated(locale, "Local backup & restore"),
        translated(
            locale,
            "Export or restore an encrypted .zfbackup archive of your settings, GB rules, chat history, stickers, and media.",
        ),
        move |ui, app| {
            if theme::soft_button(
                ui,
                &palette,
                Some(Icon::Archive),
                &gettext(app.locale, "Backup & restore…"),
                false,
            )
            .clicked()
            {
                app.actions
                    .push(Action::ShowDialog(Dialog::GbBackupRestore));
            }
        },
    );

    // #76 Device history transfer
    s.row(
        translated(locale, "Device history transfer"),
        translated(
            locale,
            "Export or merge an encrypted .zftransfer bundle between devices without copying session keys.",
        ),
        move |ui, app| {
            if theme::soft_button(
                ui,
                &palette,
                Some(Icon::Smartphone),
                &gettext(app.locale, "Transfer history…"),
                false,
            )
            .clicked()
            {
                app.actions
                    .push(Action::ShowDialog(Dialog::GbHistoryTransfer));
            }
        },
    );

    s
}

/// 21..25: Mídia, áudio e status.
fn media_status_section(app: &App) -> Section {
    let locale = app.locale;
    let palette = app.palette;
    let mut s = Section::new(translated(locale, "GB — Media, audio & status"));

    let now = crate::util::now();
    let status_count = app.statuses.iter().filter(|s| s.is_live(now)).count();
    s.row(
        gettext(locale, "Captured statuses (download & anonymous mode)").into_owned(),
        gettext(locale, "{count} status(es) saved locally. View anonymously and download photos/videos in one click.").replace("{count}", &status_count.to_string()),
        move |ui, app| {
            if theme::soft_button(ui, &palette, Some(Icon::Eye), &gettext(app.locale, "Open statuses…"), false).clicked() {
                app.actions.push(Action::Open(Page::Updates));
            }
        },
    );

    // #22 Download em massa de mídias de uma conversa
    s.row(
        gettext(locale, "Bulk chat media download").into_owned(),
        gettext(locale, "Downloads and exports all media from the currently open chat to your Downloads folder.").into_owned(),
        move |ui, app| {
            let enabled = app.open_chat.is_some();
            ui.add_enabled_ui(enabled, |ui| {
                if theme::soft_button(
                    ui,
                    &palette,
                    Some(Icon::Download),
                    &gettext(app.locale, "Download chat media"),
                    false,
                )
                .clicked()
                    && let Some(chat) = app.open_chat.clone()
                {
                    app.actions.push(Action::GbDownloadAllChatMedia(chat));
                }
            });
        },
    );

    // #23 Velocidade de áudio personalizada (1x, 1.25x, 1.5x, 1.75x, 2x, 2.5x)
    s.row(
        gettext(locale, "Default voice playback speed").into_owned(),
        gettext(locale, "Choose the default speed (1x to 2.5x).").into_owned(),
        move |ui, app| {
            let current = app.settings.voice_speed;
            egui::ComboBox::from_id_salt("gb-voice-speed")
                .selected_text(crate::audio::speed_label(current))
                .width(100.0)
                .show_ui(ui, |ui| {
                    for speed in crate::audio::SPEEDS {
                        let label = crate::audio::speed_label(speed);
                        if ui
                            .selectable_label((current - speed).abs() < 0.01, label)
                            .clicked()
                        {
                            app.actions.push(Action::SetVoiceSpeed(speed));
                        }
                    }
                });
        },
    );
    s.row(
        gettext(locale, "Cycle all speeds on voice button").into_owned(),
        gettext(
            locale,
            "Clicking the speed button (1x) cycles through 1x, 1.25x, 1.5x, 1.75x, 2x, and 2.5x.",
        )
        .into_owned(),
        |ui, app| {
            gb_switch(
                ui,
                app,
                |g| g.cycle_all_voice_speeds,
                |g, v| g.cycle_all_voice_speeds = v,
            );
        },
    );

    // #24 Download de figurinhas (informativo + disponível no menu de cada figurinha)
    s.row(
        gettext(locale, "Save stickers as PNG / WebP").into_owned(),
        gettext(
            locale,
            "Available in any sticker's context menu in chat (Save sticker PNG or WebP).",
        )
        .into_owned(),
        move |ui, app| {
            theme::text(
                ui,
                gettext(app.locale, "Active in chat"),
                theme::medium(12.5),
                palette.accent,
            );
        },
    );

    // #25 Enviar imagens sempre em qualidade máxima (HD)
    s.row(
        translated(locale, "High quality (JPEG 98) when converting images"),
        translated(
            locale,
            "Uses JPEG quality 98 when converting PNG/WebP and pasted images; original JPEGs are sent without recompression.",
        ),
        |ui, app| {
            gb_switch(
                ui,
                app,
                |g| g.send_images_hd,
                |g, v| g.send_images_hd = v,
            );
        },
    );

    // #22 Voice changer preset
    s.row(
        translated(locale, "Voice changer preset"),
        translated(
            locale,
            "Default voice effect applied to outgoing voice notes (also selectable in the voice confirmation dialog).",
        ),
        move |ui, app| {
            let current = app.settings.gb.voice_changer;
            let locale = app.locale;
            egui::ComboBox::from_id_salt("gb-voice-changer")
                .selected_text(gettext(locale, current.label()))
                .width(150.0)
                .show_ui(ui, |ui| {
                    for &effect in VoiceEffect::all() {
                        if ui
                            .selectable_label(current == effect, gettext(locale, effect.label()))
                            .clicked()
                        {
                            app.actions.push(Action::GbSetVoiceEffect(effect));
                        }
                    }
                });
        },
    );

    // #36 Large videos send mode & inline size ceiling
    s.row(
        translated(locale, "Large videos send mode"),
        translated(
            locale,
            "Choose how ZapFast Plus sends videos larger than the inline limit or in non-MP4 formats.",
        ),
        move |ui, app| {
            let current = app.settings.gb.video_send_mode;
            let locale = app.locale;
            egui::ComboBox::from_id_salt("gb-video-send-mode")
                .selected_text(gettext(locale, current.label()))
                .width(210.0)
                .show_ui(ui, |ui| {
                    for mode in VideoSendMode::ALL {
                        if ui
                            .selectable_label(current == mode, gettext(locale, mode.label()))
                            .clicked()
                            && current != mode
                        {
                            app.settings.gb.video_send_mode = mode;
                            app.actions.push(Action::GbSyncSettings);
                        }
                    }
                });
        },
    );
    s.row(
        translated(locale, "Max inline video size (MB)"),
        translated(
            locale,
            "Videos above this limit are compressed or sent as a lossless document (16 to 100 MB).",
        ),
        move |ui, app| {
            let resp = ui.add(
                egui::Slider::new(&mut app.settings.gb.max_inline_video_mb, 16..=100).suffix(" MB"),
            );
            if resp.changed() {
                app.actions.push(Action::GbSyncSettings);
            }
        },
    );

    // #37 Large files streaming
    s.row(
        translated(locale, "Large file streaming"),
        translated(
            locale,
            "Documents and media up to 2 GB are encrypted, uploaded, and downloaded directly from disk without loading the full file into RAM.",
        ),
        move |ui, app| {
            theme::text(
                ui,
                gettext(app.locale, "Up to 2 GB"),
                theme::medium(12.5),
                palette.accent,
            );
        },
    );

    // #38 Batch photos / attachments limit
    s.row(
        translated(locale, "Batch attachments limit"),
        translated(
            locale,
            "Maximum number of photos or files that can be staged and sent in a single batch (10 to 90).",
        ),
        move |ui, app| {
            let mut limit = app.settings.gb.max_batch_attachments.clamp(10, 90);
            let resp = ui.add(egui::Slider::new(&mut limit, 10..=90));
            if resp.changed() {
                app.settings.gb.max_batch_attachments = limit;
                app.actions.push(Action::GbSyncSettings);
            }
        },
    );

    // #41 Per-chat media visibility summary
    let hidden_media_chats = app
        .settings
        .gb
        .media_visibility_count_for_account(&app.account().id);
    s.row(
        translated(locale, "Per-chat media visibility"),
        gettext(
            locale,
            "{count} chat(s) with custom media privacy rules (hide inline media, keep in private cache, or skip bulk export). Configure inside any chat's info panel.",
        )
        .replace("{count}", &hidden_media_chats.to_string()),
        move |ui, app| {
            theme::text(
                ui,
                gettext(app.locale, "Per chat"),
                theme::medium(12.5),
                palette.secondary,
            );
        },
    );

    // #42 Advanced download manager
    let active_dl_count = app.gb.active_downloads.len();
    let dl_state_lbl = if app.settings.gb.download_rules.paused {
        gettext(locale, "Paused")
    } else {
        gettext(locale, "Active")
    };
    s.row(
        translated(locale, "Advanced download manager"),
        gettext(
            locale,
            "{state} • {count} active/queued download(s) • Auto-download ceiling: {mb} MB.",
        )
        .replace("{state}", &dl_state_lbl)
        .replace("{count}", &active_dl_count.to_string())
        .replace(
            "{mb}",
            &app.settings.gb.download_rules.max_auto_mb.to_string(),
        ),
        move |ui, app| {
            if theme::soft_button(
                ui,
                &palette,
                Some(Icon::Download),
                &gettext(app.locale, "Download manager…"),
                false,
            )
            .clicked()
            {
                app.actions.push(Action::ShowDialog(Dialog::GbDownloads));
            }
        },
    );

    // #31 Status HD quality
    s.row(
        translated(locale, "Publish statuses in HD quality"),
        translated(
            locale,
            "Uploads status photos and videos at higher resolution and bitrate by default.",
        ),
        |ui, app| {
            let mut on = app.settings.gb.status_hd_quality;
            let resp = widgets::switch(ui, &mut on);
            theme::reveal_focus(&resp);
            if resp.changed() {
                app.settings.gb.status_hd_quality = on;
                app.gb.status_publish_hd = on;
                app.actions.push(Action::GbSyncSettings);
            }
        },
    );

    // #30 Status long video split segment length
    s.row(
        translated(locale, "Long status video clip length"),
        translated(
            locale,
            "Automatically splits longer status videos into consecutive 30s or 60s parts.",
        ),
        move |ui, app| {
            let current = if app.settings.gb.status_video_segment_secs >= 60 {
                60
            } else {
                30
            };
            ui.horizontal(|ui| {
                for secs in [30u32, 60u32] {
                    let label = format!("{secs}s");
                    if theme::soft_button(ui, &palette, None, &label, current == secs).clicked() {
                        app.settings.gb.status_video_segment_secs = secs;
                        app.gb.status_publish_seg_secs = secs;
                        app.actions.push(Action::GbSyncSettings);
                    }
                }
            });
        },
    );

    // #32 New status notifications
    let watched_status_count = app.settings.gb.notify_status_contacts.len();
    let watched_desc = if watched_status_count == 0 {
        gettext(
            locale,
            "Notify when any contact publishes a new Status update (use the bell icon in Updates to watch specific contacts).",
        )
        .into_owned()
    } else {
        gettext(
            locale,
            "Notify when watched contacts publish a new Status update ({count} contact(s) watched).",
        )
        .replace("{count}", &watched_status_count.to_string())
    };
    s.row(
        translated(locale, "New status notifications"),
        watched_desc,
        |ui, app| {
            gb_switch(
                ui,
                app,
                |g| g.notify_new_status,
                |g, v| g.notify_new_status = v,
            );
        },
    );

    s
}

/// 26..30: Interface e organização.
fn app_icon_preview(style: AppIconStyle, size: f32) -> egui::Image<'static> {
    let uri = match style {
        AppIconStyle::ZapFastPlus => "bytes://gb-app-icon/zapfast-plus",
        AppIconStyle::WhatsAppDesktop => "bytes://gb-app-icon/whatsapp-desktop",
        AppIconStyle::WhatsAppPlus => "bytes://gb-app-icon/whatsapp-plus",
    };
    egui::Image::from_bytes(uri, crate::util::app_icon_png(style))
        .fit_to_exact_size(vec2(size, size))
}

fn interface_section(app: &App) -> Section {
    let locale = app.locale;
    let palette = app.palette;
    let mut s = Section::new(translated(locale, "GB — Interface & organization"));

    s.row(
        gettext(locale, "App icon").into_owned(),
        gettext(
            locale,
            "Choose the icon for the window, tray, and installed launcher. Flatpak manages its own launcher icon.",
        )
        .into_owned(),
        |ui, app| {
            let current = app.settings.gb.app_icon_style;
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.add(app_icon_preview(current, 44.0));
                egui::ComboBox::from_id_salt("gb-app-icon")
                    .selected_text(gettext(app.locale, current.label()))
                    .width(175.0)
                    .show_ui(ui, |ui| {
                        for style in AppIconStyle::ALL {
                            ui.horizontal(|ui| {
                                let picture = ui.add(
                                    app_icon_preview(style, 34.0).sense(Sense::click()),
                                );
                                let choice = ui.selectable_label(
                                    current == style,
                                    gettext(app.locale, style.label()),
                                );
                                if (picture.clicked() || choice.clicked()) && current != style {
                                    app.actions.push(Action::GbSetAppIcon(style));
                                    ui.close();
                                }
                            });
                        }
                    });
            });
        },
    );

    // #26 Abas separadas no topo (Conversas, Não lidas, Grupos, Favoritos)
    s.row(
        gettext(locale, "Separate top tabs (GB style)").into_owned(),
        gettext(
            locale,
            "Shows a tab bar with unread counters for Chats, Unread, Groups, and Favorites.",
        )
        .into_owned(),
        |ui, app| {
            gb_switch(
                ui,
                app,
                |g| g.classic_chat_tabs,
                |g, v| g.classic_chat_tabs = v,
            );
        },
    );

    // #27 Fixar mais de 3 conversas no topo
    let local_pins = app.settings.gb.local_pinned_chats.len();
    s.row(
        gettext(locale, "Pin more than 3 chats to top").into_owned(),
        gettext(
            locale,
            "Pins extra chats locally beyond WhatsApp's 3-pin limit ({count} pinned locally).",
        )
        .replace("{count}", &local_pins.to_string()),
        |ui, app| {
            gb_switch(
                ui,
                app,
                |g| g.unlimited_local_pins,
                |g, v| g.unlimited_local_pins = v,
            );
        },
    );

    // #28 Notificação personalizada por contato (som + alerta de online)
    s.block(
        vec![
            Text::from(gettext(locale, "Contact online alerts").into_owned()),
            Text::from("notificacao personalizada contato online"),
        ],
        move |ui, app| {
            theme::text(
                ui,
                gettext(app.locale, "Contact online alerts"),
                theme::medium(13.5),
                palette.text,
            );
            theme::text(
                ui,
                gettext(app.locale, "Sends a native notification when a watched contact comes online (also configurable from the chat menu or contact info)."),
                theme::regular(12.0),
                palette.secondary,
            );
            if app.settings.gb.notify_online_contacts.is_empty() {
                theme::text(
                    ui,
                    gettext(app.locale, "No watched contacts yet."),
                    theme::regular(12.0),
                    palette.dim,
                );
            } else {
                let mut remove_jid = None;
                for jid in &app.settings.gb.notify_online_contacts {
                    let name = app.display_name(jid);
                    ui.horizontal(|ui| {
                        theme::text(ui, &name, theme::regular(12.5), palette.text);
                        if ui.small_button(gettext(app.locale, "Remove")).clicked() {
                            remove_jid = Some(jid.clone());
                        }
                    });
                }
                if let Some(jid) = remove_jid {
                    app.actions.push(Action::GbToggleWatchOnline(jid));
                }
            }
            if let Some(open) = app.open_chat.clone() {
                let watched = app.settings.gb.is_watching_online(&open);
                let label = if watched {
                    gettext(app.locale, "Stop watching open chat")
                } else {
                    gettext(app.locale, "Watch open chat online")
                };
                if theme::soft_button(ui, &palette, Some(Icon::Bell), &label, watched).clicked() {
                    app.actions.push(Action::GbToggleWatchOnline(open));
                }
            }
            ui.add_space(8.0);
        },
    );

    // #29 Personalização de fontes, tamanho do texto e arredondamento das bolhas
    s.row(
        gettext(locale, "Bubble corner radius").into_owned(),
        gettext(
            locale,
            "Adjust bubble corner rounding (0 = theme default, up to 24 px).",
        )
        .into_owned(),
        move |ui, app| {
            let resp = ui.add(
                egui::Slider::new(&mut app.settings.gb.bubble_corner_radius, 0.0..=24.0)
                    .step_by(1.0)
                    .suffix(" px"),
            );
            if resp.changed() {
                app.actions.push(Action::GbSyncSettings);
            }
        },
    );
    s.row(
        gettext(locale, "Message text size").into_owned(),
        gettext(
            locale,
            "Dedicated scale for text inside message bubbles (80% to 150%).",
        )
        .into_owned(),
        move |ui, app| {
            let mut pct = (app.settings.gb.message_font_scale * 100.0).round();
            let resp = ui.add(
                egui::Slider::new(&mut pct, 80.0..=150.0)
                    .step_by(5.0)
                    .suffix("%"),
            );
            if resp.changed() {
                app.settings.gb.message_font_scale = (pct / 100.0).clamp(0.8, 1.5);
                app.actions.push(Action::GbSyncSettings);
            }
        },
    );
    s.row(
        gettext(locale, "Use monospace font in messages").into_owned(),
        gettext(locale, "Applies monospace typography to message bodies.").into_owned(),
        |ui, app| {
            gb_switch(
                ui,
                app,
                |g| g.monospace_messages,
                |g, v| g.monospace_messages = v,
            );
        },
    );

    // #30 Papel de parede diferente por conversa
    let wp_count = app
        .settings
        .gb
        .chat_wallpapers_count_for_account(&app.account().id);
    s.row(
        gettext(locale, "Per-chat wallpaper").into_owned(),
        gettext(locale, "{count} chat(s) with a custom wallpaper. Also accessible from the \"More\" menu at the top of each chat.").replace("{count}", &wp_count.to_string()),
        move |ui, app| {
            let enabled = app.open_chat.is_some();
            ui.add_enabled_ui(enabled, |ui| {
                if theme::soft_button(
                    ui,
                    &palette,
                    Some(Icon::Image),
                    &gettext(app.locale, "Customize open chat…"),
                    false,
                )
                .clicked()
                    && let Some(chat) = app.open_chat.clone()
                {
                    app.actions
                        .push(Action::ShowDialog(Dialog::GbChatWallpaper(chat)));
                }
            });
        },
    );

    // #47 Emoji style switcher + live preview + custom folder + cache clear
    s.row(
        translated(locale, "Emoji style"),
        translated(
            locale,
            "Choose the emoji pack rendered across chats, sidebar, and pickers at runtime.",
        ),
        move |ui, app| {
            let current = app.settings.gb.emoji_style;
            let locale = app.locale;
            egui::ComboBox::from_id_salt("gb-emoji-style")
                .selected_text(gettext(locale, current.label()))
                .width(175.0)
                .show_ui(ui, |ui| {
                    for &style in EmojiStyle::all() {
                        if ui
                            .selectable_label(current == style, gettext(locale, style.label()))
                            .clicked()
                            && current != style
                        {
                            app.actions.push(Action::GbSetEmojiStyle(style));
                        }
                    }
                });
        },
    );
    s.block(
        vec![
            translated(locale, "Emoji style"),
            translated(locale, "Emoji preview"),
            translated(locale, "Custom emoji folder"),
            translated(locale, "Clear emoji cache"),
        ],
        move |ui, app| {
            const PREVIEW_EMOJIS: [&str; 8] = ["😀", "😂", "❤️", "🔥", "👍🏽", "🇧🇷", "🎉", "🚀"];
            let locale = app.locale;
            Frame::new()
                .fill(palette.surface)
                .stroke(Stroke::new(1.0, palette.outline))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::symmetric(10, 8))
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        theme::text(
                            ui,
                            gettext(locale, "Preview:"),
                            theme::medium(12.5),
                            palette.secondary,
                        );
                        for cluster in PREVIEW_EMOJIS {
                            let (rect, _) =
                                ui.allocate_exact_size(Vec2::splat(24.0), egui::Sense::hover());
                            if ui.is_rect_visible(rect) {
                                crate::emoji::paint_cluster(ui, cluster, rect);
                            }
                        }
                    });
                });
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                if theme::soft_button(
                    ui,
                    &palette,
                    Some(Icon::Smile),
                    &gettext(locale, "Choose custom emoji folder…"),
                    false,
                )
                .clicked()
                {
                    app.actions.push(Action::GbPickEmojiDir);
                }
                if theme::soft_button(
                    ui,
                    &palette,
                    Some(Icon::Trash),
                    &gettext(locale, "Clear emoji cache"),
                    false,
                )
                .clicked()
                {
                    app.actions.push(Action::GbClearEmojiCache);
                }
            });
            if let Some(dir) = &app.settings.gb.emoji_custom_dir {
                theme::text(
                    ui,
                    gettext(locale, "Custom emoji folder: {path}")
                        .replace("{path}", &dir.display().to_string()),
                    theme::regular(11.5),
                    palette.secondary,
                );
            }
            ui.add_space(8.0);
        },
    );

    s
}

/// Renders fired reminder banners at the top of the conversation area (#20).
pub fn reminder_banner(app: &mut App, ui: &mut egui::Ui) {
    let locale = app.locale;
    let account_id = &app.account().id;
    let account_count = app.accounts.len();
    let list: Vec<crate::gb::MessageReminder> = app
        .gb
        .active_reminders
        .iter()
        .filter(|rem| {
            crate::gb::belongs_to_account(rem.account_id.as_ref(), account_id, account_count)
        })
        .cloned()
        .collect();
    if list.is_empty() {
        return;
    }
    let palette = app.palette;
    for rem in list {
        Frame::new()
            .fill(palette.surface_active)
            .stroke(Stroke::new(1.0, palette.accent))
            .inner_margin(Margin::symmetric(12, 8))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    theme::icon(ui, Icon::Bell, 15.0, palette.accent);
                    theme::text(
                        ui,
                        gettext(locale, "Reminder ({name}): {preview}")
                            .replace("{name}", &rem.chat_label)
                            .replace("{preview}", &rem.preview),
                        theme::medium(13.0),
                        palette.text,
                    );
                    if theme::soft_button(
                        ui,
                        &palette,
                        None,
                        &gettext(app.locale, "Go to message"),
                        true,
                    )
                    .clicked()
                    {
                        app.actions.push(Action::OpenMessage {
                            chat: rem.chat.clone(),
                            message: rem.message_id.clone(),
                        });
                        app.actions.push(Action::GbDismissReminder(rem.id));
                    }
                    if theme::soft_button(
                        ui,
                        &palette,
                        Some(Icon::X),
                        &gettext(app.locale, "Dismiss"),
                        false,
                    )
                    .clicked()
                    {
                        app.actions.push(Action::GbDismissReminder(rem.id));
                    }
                });
            });
    }
}

/// Preferred width for GB modal dialogs.
pub fn dialog_width(dialog: &Dialog, viewport_width: f32) -> Option<f32> {
    let max_fit = (viewport_width - 48.0).max(300.0);
    match dialog {
        Dialog::GbBroadcast => Some(480.0_f32.min(max_fit)),
        Dialog::GbScheduleMessage(_) => Some(420.0_f32.min(max_fit)),
        Dialog::GbConfirmSticker | Dialog::GbConfirmCall { .. } => Some(380.0_f32.min(max_fit)),
        Dialog::GbConfirmVoice => Some(420.0_f32.min(max_fit)),
        Dialog::GbSelectText(_) | Dialog::GbChatWallpaper(_) => Some(460.0_f32.min(max_fit)),
        Dialog::GbBrowser => Some((viewport_width * 0.78).clamp(520.0, 920.0).min(max_fit)),
        Dialog::GbChatPrivacy(_) => Some(460.0_f32.min(max_fit)),
        Dialog::GbCallBlocker => Some(520.0_f32.min(max_fit)),
        Dialog::GbSelectiveCleanup => Some(520.0_f32.min(max_fit)),
        Dialog::GbBackupRestore | Dialog::GbHistoryTransfer => Some(500.0_f32.min(max_fit)),
        Dialog::GbDownloads => Some(540.0_f32.min(max_fit)),
        _ => None,
    }
}

/// Renders GB dialogs inside `dialogs::show`. Returns `true` if `dialog` was handled.
pub fn show_dialog(app: &mut App, ui: &mut egui::Ui, dialog: &Dialog) -> bool {
    let locale = app.locale;
    let palette = app.palette;
    match dialog {
        Dialog::GbBroadcast => {
            show_broadcast_dialog(app, ui);
            true
        }
        Dialog::GbScheduleMessage(chat) => {
            show_schedule_dialog(app, ui, chat);
            true
        }
        Dialog::GbConfirmSticker => {
            theme::text(
                ui,
                gettext(app.locale, "Send sticker?"),
                theme::semibold(16.0),
                palette.text,
            );
            theme::text(
                ui,
                gettext(
                    app.locale,
                    "Sticker send confirmation is enabled in GB settings.",
                ),
                theme::regular(13.0),
                palette.secondary,
            );
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if theme::pill_button(ui, &palette, &gettext(app.locale, "Send"), true).clicked() {
                    app.actions.push(Action::GbSendConfirmedSticker);
                }
                if theme::soft_button(ui, &palette, None, &gettext(app.locale, "Cancel"), false)
                    .clicked()
                {
                    app.gb.pending_sticker_confirm = None;
                    app.dialog = None;
                }
            });
            true
        }
        Dialog::GbConfirmVoice => {
            theme::text(
                ui,
                gettext(locale, "Send voice note?"),
                theme::semibold(16.0),
                palette.text,
            );
            theme::text(
                ui,
                gettext(
                    locale,
                    "Voice note send confirmation is enabled in GB settings.",
                ),
                theme::regular(13.0),
                palette.secondary,
            );
            ui.add_space(4.0);
            let current_effect = app.settings.gb.voice_changer;
            let preview_busy = app.gb.voice_preview_busy;
            ui.horizontal_wrapped(|ui| {
                theme::text(
                    ui,
                    gettext(locale, "Voice effect:"),
                    theme::medium(12.5),
                    palette.secondary,
                );
                egui::ComboBox::from_id_salt("gb-confirm-voice-effect")
                    .selected_text(gettext(locale, current_effect.label()))
                    .width(145.0)
                    .show_ui(ui, |ui| {
                        for &effect in VoiceEffect::all() {
                            if ui
                                .selectable_label(
                                    current_effect == effect,
                                    gettext(locale, effect.label()),
                                )
                                .clicked()
                            {
                                app.actions.push(Action::GbSetVoiceEffect(effect));
                            }
                        }
                    });
                ui.add_enabled_ui(!preview_busy, |ui| {
                    if theme::soft_button(
                        ui,
                        &palette,
                        Some(Icon::Play),
                        &gettext(locale, "Preview voice"),
                        false,
                    )
                    .clicked()
                    {
                        app.actions.push(Action::GbPreviewVoiceEffect);
                    }
                });
                if preview_busy {
                    theme::spinner(ui, 15.0, palette.accent);
                }
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if theme::pill_button(ui, &palette, &gettext(locale, "Send voice note"), true)
                    .clicked()
                {
                    app.actions.push(Action::GbSendConfirmedVoice);
                }
                if theme::soft_button(ui, &palette, None, &gettext(locale, "Discard"), false)
                    .clicked()
                {
                    app.gb.pending_voice_confirm = None;
                    app.gb.voice_preview_samples = None;
                    app.dialog = None;
                }
            });
            true
        }
        Dialog::GbConfirmCall { chat, video } => {
            let kind_video = *video;
            let name = app.display_name(chat);
            theme::text(
                ui,
                if kind_video {
                    gettext(locale, "Start video call?")
                } else {
                    gettext(locale, "Start voice call?")
                },
                theme::semibold(16.0),
                palette.text,
            );
            theme::text(
                ui,
                gettext(locale, "Do you really want to call {name}?").replace("{name}", &name),
                theme::regular(13.0),
                palette.secondary,
            );
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if theme::pill_button(ui, &palette, &gettext(app.locale, "Call"), true).clicked() {
                    app.actions.push(Action::GbStartConfirmedCall {
                        chat: chat.clone(),
                        video: *video,
                    });
                }
                if theme::soft_button(ui, &palette, None, &gettext(app.locale, "Cancel"), false)
                    .clicked()
                {
                    app.dialog = None;
                }
            });
            true
        }
        Dialog::GbSelectText(text) => {
            theme::text(
                ui,
                gettext(app.locale, "Copy message excerpt"),
                theme::semibold(16.0),
                palette.text,
            );
            theme::text(
                ui,
                gettext(
                    app.locale,
                    "Select the exact part you want and copy with Ctrl+C.",
                ),
                theme::regular(12.5),
                palette.secondary,
            );
            let mut copy = text.clone();
            egui::ScrollArea::vertical()
                .max_height(260.0)
                .show(ui, |ui| {
                    ui.add(
                        egui::TextEdit::multiline(&mut copy)
                            .desired_width(f32::INFINITY)
                            .desired_rows(6)
                            .font(theme::regular(13.5))
                            .text_color(palette.text),
                    );
                });
            ui.horizontal(|ui| {
                if theme::pill_button(ui, &palette, &gettext(app.locale, "Copy all"), true)
                    .clicked()
                {
                    app.actions.push(Action::CopyText(text.clone()));
                    app.dialog = None;
                }
                if theme::soft_button(ui, &palette, None, &gettext(app.locale, "Close"), false)
                    .clicked()
                {
                    app.dialog = None;
                }
            });
            true
        }
        Dialog::GbChatWallpaper(chat) => {
            show_chat_wallpaper_dialog(app, ui, chat);
            true
        }
        Dialog::GbBrowser => {
            if let Some(browser_action) =
                super::browser::show_browser(&mut app.gb.browser, &palette, locale, ui)
            {
                match browser_action {
                    super::browser::BrowserUiAction::OpenExternal(url) => {
                        app.actions.push(Action::OpenUrlExternal(url));
                    }
                    super::browser::BrowserUiAction::CopyUrl(url) => {
                        app.actions.push(Action::CopyText(url));
                    }
                    super::browser::BrowserUiAction::Close => {
                        app.dialog = None;
                    }
                }
            }
            true
        }
        Dialog::GbChatPrivacy(chat) => {
            show_chat_privacy_dialog(app, ui, chat);
            true
        }
        Dialog::GbCallBlocker => {
            show_call_blocker_dialog(app, ui);
            true
        }
        Dialog::GbSelectiveCleanup => {
            show_selective_cleanup_dialog(app, ui);
            true
        }
        Dialog::GbBackupRestore => {
            show_backup_restore_dialog(app, ui);
            true
        }
        Dialog::GbHistoryTransfer => {
            show_history_transfer_dialog(app, ui);
            true
        }
        Dialog::GbDownloads => {
            show_downloads_dialog(app, ui);
            true
        }
        _ => false,
    }
}

/// Audience/privacy selector shown when publishing a WhatsApp Status:
/// Phone default, My contacts, My contacts except..., or Only share with...
pub(super) fn status_audience_controls(
    app: &mut App,
    ui: &mut egui::Ui,
    locale: crate::i18n::Locale,
    palette: &theme::Palette,
    busy: bool,
) {
    use crate::gb::StatusAudienceMode;
    theme::text(
        ui,
        gettext(locale, "Who can see this status:"),
        theme::medium(11.5),
        palette.secondary,
    );
    ui.add_space(3.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
        let choices = [
            (StatusAudienceMode::Default, gettext(locale, "Default")),
            (StatusAudienceMode::Contacts, gettext(locale, "My contacts")),
            (StatusAudienceMode::Exclude, gettext(locale, "Except…")),
            (
                StatusAudienceMode::OnlyShareWith,
                gettext(locale, "Only with…"),
            ),
        ];
        for (mode, label) in choices {
            let active = app.gb.status_audience_mode == mode;
            ui.add_enabled_ui(!busy, |ui| {
                if theme::soft_button(ui, palette, None, &label, active).clicked() {
                    app.gb.status_audience_mode = mode;
                }
            });
        }
    });

    if matches!(
        app.gb.status_audience_mode,
        StatusAudienceMode::Exclude | StatusAudienceMode::OnlyShareWith
    ) {
        ui.add_space(4.0);
        let count = app.gb.status_audience_selected.len();
        let hint_line = if app.gb.status_audience_mode == StatusAudienceMode::Exclude {
            gettext(locale, "Excluded contacts: {count}").replace("{count}", &count.to_string())
        } else {
            gettext(locale, "Selected contacts: {count}").replace("{count}", &count.to_string())
        };
        ui.horizontal(|ui| {
            theme::text(ui, hint_line, theme::medium(11.5), palette.accent);
            if count > 0 {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .add_enabled(
                            !busy,
                            egui::Button::new(
                                egui::RichText::new(gettext(locale, "Clear").as_ref())
                                    .font(theme::regular(11.0))
                                    .color(palette.secondary),
                            )
                            .frame(false),
                        )
                        .clicked()
                    {
                        app.gb.status_audience_selected.clear();
                    }
                });
            }
        });
        ui.add_space(2.0);
        ui.add_enabled(
            !busy,
            egui::TextEdit::singleline(&mut app.gb.status_audience_search)
                .hint_text(gettext(locale, "Filter contacts…").as_ref())
                .desired_width(f32::INFINITY)
                .font(theme::regular(11.5))
                .text_color(palette.text),
        );
        ui.add_space(3.0);
        let query = app.gb.status_audience_search.trim().to_lowercase();
        let mut candidates: Vec<(String, String)> = Vec::new();
        let mut seen = std::collections::HashSet::new();
        let me = app.me.clone();
        let me_lid = app.me_lid.clone();
        for chat in &app.chats {
            if crate::blocking::eligible(&chat.id, me.as_deref(), me_lid.as_deref())
                && seen.insert(chat.id.clone())
            {
                let name = app.chat_title(chat);
                candidates.push((chat.id.clone(), name));
            }
        }
        for contact in app.contacts.values() {
            if crate::blocking::eligible(&contact.id, me.as_deref(), me_lid.as_deref())
                && seen.insert(contact.id.clone())
            {
                let name = app.display_name(&contact.id);
                candidates.push((contact.id.clone(), name));
            }
        }
        if !query.is_empty() {
            candidates.retain(|(id, name)| {
                name.to_lowercase().contains(&query) || id.to_lowercase().contains(&query)
            });
        }
        candidates.sort_by_key(|a| a.1.to_lowercase());
        Frame::new()
            .fill(palette.panel)
            .stroke(Stroke::new(1.0, palette.outline))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(Margin::symmetric(6, 4))
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("gb-status-audience-list")
                    .max_height(130.0)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if candidates.is_empty() {
                            theme::text(
                                ui,
                                gettext(locale, "No contacts found"),
                                theme::regular(11.5),
                                palette.dim,
                            );
                        } else {
                            for (jid, name) in candidates.iter().take(200) {
                                let mut checked = app.gb.status_audience_selected.contains(jid);
                                if ui
                                    .add_enabled(!busy, egui::Checkbox::new(&mut checked, name))
                                    .changed()
                                {
                                    if checked {
                                        app.gb.status_audience_selected.insert(jid.clone());
                                    } else {
                                        app.gb.status_audience_selected.remove(jid);
                                    }
                                }
                            }
                        }
                    });
            });
    }
}

fn show_chat_privacy_dialog(app: &mut App, ui: &mut egui::Ui, chat: &str) {
    let locale = app.locale;
    let palette = app.palette;
    let is_group = ChatKind::from_id(chat) == ChatKind::Group;
    let name = app
        .chat(chat)
        .map(|c| app.chat_title(c))
        .unwrap_or_else(|| app.display_name(chat));

    let draft_id = egui::Id::unique("gb-chat-privacy-draft");
    let stored: Option<(String, ChatPrivacyOverride, ChatMediaVisibility)> =
        ui.data_mut(|d| d.get_temp(draft_id));
    let (mut draft, mut media_vis) = match stored {
        Some((ref saved_chat, ov, vis)) if saved_chat == chat => (ov, vis),
        _ => (
            app.settings.gb.chat_privacy_for(chat),
            app.settings
                .gb
                .media_visibility_for_account(&app.account().id, chat),
        ),
    };

    theme::text(
        ui,
        gettext(locale, "Chat privacy: {name}").replace("{name}", &name),
        theme::semibold(16.0),
        palette.text,
    );
    theme::paragraph(
        ui,
        gettext(
            locale,
            "Overrides global privacy settings for this conversation only.",
        ),
        theme::regular(12.5),
        palette.secondary,
    );
    ui.add_space(4.0);

    ui.checkbox(
        &mut draft.hide_blue_ticks,
        gettext(locale, "Hide blue ticks (read receipts)").as_ref(),
    );
    ui.checkbox(
        &mut draft.hide_second_tick,
        gettext(locale, "Hide 2nd tick (passive delivery receipt)").as_ref(),
    );
    ui.checkbox(
        &mut draft.hide_typing_recording,
        gettext(locale, "Hide typing and recording indicator").as_ref(),
    );
    if !is_group {
        ui.checkbox(
            &mut draft.hide_status_view,
            gettext(locale, "Hide status view receipt").as_ref(),
        );
    }
    if is_group {
        ui.checkbox(
            &mut draft.ghost_mode,
            gettext(
                locale,
                "Group ghost mode (hide receipts, typing, and pause auto-replies)",
            )
            .as_ref(),
        );
    }

    ui.add_space(4.0);
    ui.horizontal(|ui| {
        theme::text(
            ui,
            gettext(locale, "View-once handling:"),
            theme::medium(12.5),
            palette.secondary,
        );
        let current_override = draft.effective_view_once_mode();
        let vo_label = match current_override {
            None => gettext(locale, "Inherit global"),
            Some(crate::gb::ViewOnceMode::Preserve) => gettext(locale, "Always preserve"),
            Some(crate::gb::ViewOnceMode::StrictOnce) => gettext(locale, "View once only"),
            Some(crate::gb::ViewOnceMode::PhoneOnly) => gettext(locale, "Phone only"),
        };
        egui::ComboBox::from_id_salt("gb-chat-privacy-view-once")
            .selected_text(vo_label)
            .width(160.0)
            .show_ui(ui, |ui| {
                for (val, lbl) in [
                    (None, gettext(locale, "Inherit global")),
                    (
                        Some(crate::gb::ViewOnceMode::Preserve),
                        gettext(locale, "Always preserve"),
                    ),
                    (
                        Some(crate::gb::ViewOnceMode::StrictOnce),
                        gettext(locale, "View once only"),
                    ),
                    (
                        Some(crate::gb::ViewOnceMode::PhoneOnly),
                        gettext(locale, "Phone only"),
                    ),
                ] {
                    if ui.selectable_label(current_override == val, lbl).clicked() {
                        draft.set_view_once_mode(val);
                    }
                }
            });
    });

    ui.add_space(6.0);
    theme::text(
        ui,
        gettext(locale, "Media visibility"),
        theme::semibold(13.5),
        palette.text,
    );
    ui.checkbox(
        &mut media_vis.hide_in_chat,
        gettext(locale, "Hide in chat").as_ref(),
    );
    ui.checkbox(
        &mut media_vis.skip_external_save,
        gettext(locale, "Keep in private cache (skip download folder)").as_ref(),
    );
    ui.checkbox(
        &mut media_vis.skip_media_export,
        gettext(locale, "Skip media export").as_ref(),
    );

    ui.add_space(8.0);
    let mut clear_draft = false;
    ui.horizontal(|ui| {
        if theme::pill_button(ui, &palette, &gettext(locale, "Save"), true).clicked() {
            app.actions
                .push(Action::GbSetChatPrivacy(chat.to_owned(), draft));
            app.actions
                .push(Action::GbSetChatMediaVisibility(chat.to_owned(), media_vis));
            app.dialog = None;
            clear_draft = true;
        }
        if theme::soft_button(
            ui,
            &palette,
            None,
            &gettext(locale, "Reset to global"),
            false,
        )
        .clicked()
        {
            app.actions
                .push(Action::GbClearChatPrivacy(chat.to_owned()));
            app.actions.push(Action::GbSetChatMediaVisibility(
                chat.to_owned(),
                ChatMediaVisibility::default(),
            ));
            app.dialog = None;
            clear_draft = true;
        }
        if theme::soft_button(ui, &palette, None, &gettext(locale, "Cancel"), false).clicked() {
            app.dialog = None;
            clear_draft = true;
        }
    });

    ui.data_mut(|d| {
        if clear_draft {
            d.remove::<(String, ChatPrivacyOverride, ChatMediaVisibility)>(draft_id);
        } else {
            d.insert_temp(draft_id, (chat.to_owned(), draft, media_vis));
        }
    });
}

fn show_call_blocker_dialog(app: &mut App, ui: &mut egui::Ui) {
    let locale = app.locale;
    let palette = app.palette;

    theme::text(
        ui,
        gettext(locale, "Call blocker"),
        theme::semibold(16.0),
        palette.text,
    );
    theme::paragraph(
        ui,
        gettext(
            locale,
            "Choose which contacts can call you, or block calls from unknown numbers.",
        ),
        theme::regular(12.5),
        palette.secondary,
    );

    ui.horizontal(|ui| {
        let mut block_unknown = app.settings.gb.block_unknown_callers;
        let resp = widgets::switch(ui, &mut block_unknown);
        theme::reveal_focus(&resp);
        if resp.changed() {
            app.settings.gb.block_unknown_callers = block_unknown;
            app.actions.push(Action::GbSyncSettings);
        }
        theme::text(
            ui,
            gettext(locale, "Block unknown callers"),
            theme::medium(13.5),
            palette.text,
        );
    });

    ui.add_space(6.0);
    let blocked: Vec<(String, CallBlockAction)> = app
        .settings
        .gb
        .blocked_callers
        .iter()
        .map(|(k, v)| (k.clone(), *v))
        .collect();
    theme::text(
        ui,
        gettext(locale, "Blocked callers ({count})").replace("{count}", &blocked.len().to_string()),
        theme::medium(13.0),
        palette.text,
    );
    if blocked.is_empty() {
        theme::text(
            ui,
            gettext(locale, "No per-contact call rules yet."),
            theme::regular(12.0),
            palette.dim,
        );
    } else {
        egui::ScrollArea::vertical()
            .id_salt("gb-blocked-callers-list")
            .max_height(130.0)
            .show(ui, |ui| {
                for (jid, action) in &blocked {
                    let label = app
                        .chat(jid)
                        .map(|c| app.chat_title(c))
                        .unwrap_or_else(|| app.display_name(jid));
                    ui.horizontal(|ui| {
                        theme::text(ui, &label, theme::regular(12.5), palette.text);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.small_button(gettext(locale, "Allow")).clicked() {
                                app.actions.push(Action::GbSetCallBlock(jid.clone(), None));
                            }
                            egui::ComboBox::from_id_salt(("gb-call-rule-existing", jid))
                                .selected_text(gettext(locale, action.label()))
                                .width(130.0)
                                .show_ui(ui, |ui| {
                                    for opt in CallBlockAction::ALL {
                                        if ui
                                            .selectable_label(
                                                *action == opt,
                                                gettext(locale, opt.label()),
                                            )
                                            .clicked()
                                        {
                                            app.actions.push(Action::GbSetCallBlock(
                                                jid.clone(),
                                                Some(opt),
                                            ));
                                        }
                                    }
                                });
                        });
                    });
                }
            });
    }

    ui.add_space(6.0);
    theme::text(
        ui,
        gettext(locale, "Contacts"),
        theme::medium(13.0),
        palette.text,
    );
    ui.add(
        egui::TextEdit::singleline(&mut app.gb.call_blocker_search)
            .hint_text(gettext(locale, "Search contacts…").as_ref())
            .desired_width(f32::INFINITY)
            .font(theme::regular(13.0))
            .text_color(palette.text),
    );
    let needle = app.gb.call_blocker_search.trim().to_lowercase();
    let contacts: Vec<(String, String)> = app
        .chats
        .iter()
        .filter(|c| !c.is_group() && !c.is_channel())
        .map(|c| (c.id.clone(), app.chat_title(c)))
        .filter(|(_, name)| needle.is_empty() || name.to_lowercase().contains(&needle))
        .collect();

    egui::ScrollArea::vertical()
        .id_salt("gb-call-blocker-contacts")
        .max_height(180.0)
        .show(ui, |ui| {
            for (jid, name) in &contacts {
                let current = app.settings.gb.blocked_callers.get(jid).copied();
                let current_lbl = match current {
                    None => gettext(locale, "Allow"),
                    Some(act) => gettext(locale, act.label()),
                };
                ui.horizontal(|ui| {
                    theme::text(ui, name, theme::regular(12.5), palette.text);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        egui::ComboBox::from_id_salt(("gb-call-rule-contact", jid))
                            .selected_text(current_lbl)
                            .width(135.0)
                            .show_ui(ui, |ui| {
                                if ui
                                    .selectable_label(current.is_none(), gettext(locale, "Allow"))
                                    .clicked()
                                {
                                    app.actions.push(Action::GbSetCallBlock(jid.clone(), None));
                                }
                                for opt in CallBlockAction::ALL {
                                    if ui
                                        .selectable_label(
                                            current == Some(opt),
                                            gettext(locale, opt.label()),
                                        )
                                        .clicked()
                                    {
                                        app.actions
                                            .push(Action::GbSetCallBlock(jid.clone(), Some(opt)));
                                    }
                                }
                            });
                    });
                });
            }
        });

    ui.add_space(6.0);
    if theme::soft_button(ui, &palette, None, &gettext(locale, "Close"), false).clicked() {
        app.dialog = None;
    }
}

fn show_selective_cleanup_dialog(app: &mut App, ui: &mut egui::Ui) {
    let locale = app.locale;
    let palette = app.palette;
    let busy = app.gb.cleanup_busy;
    let mut filter_changed = false;

    theme::text(
        ui,
        gettext(locale, "Selective message cleanup"),
        theme::semibold(16.0),
        palette.text,
    );
    theme::paragraph(
        ui,
        gettext(
            locale,
            "Filter local archived messages and cached files, preview the impact, and clean safely.",
        ),
        theme::regular(12.5),
        palette.secondary,
    );

    // Scope selector
    let chat_choices: Vec<(String, String)> = app
        .chats
        .iter()
        .map(|c| (c.id.clone(), app.chat_title(c)))
        .collect();
    let scope_label = match app.gb.cleanup_filter.chat.as_deref() {
        None => gettext(locale, "All chats").into_owned(),
        Some(id) => chat_choices
            .iter()
            .find(|(cid, _)| cid == id)
            .map(|(_, name)| name.clone())
            .unwrap_or_else(|| app.display_name(id)),
    };
    ui.add_enabled_ui(!busy, |ui| {
        ui.horizontal(|ui| {
            theme::text(
                ui,
                gettext(locale, "Scope:"),
                theme::medium(12.5),
                palette.secondary,
            );
            egui::ComboBox::from_id_salt("gb-cleanup-scope")
                .selected_text(&scope_label)
                .width(260.0)
                .show_ui(ui, |ui| {
                    if ui
                        .selectable_label(
                            app.gb.cleanup_filter.chat.is_none(),
                            gettext(locale, "All chats"),
                        )
                        .clicked()
                    {
                        app.gb.cleanup_filter.chat = None;
                        filter_changed = true;
                    }
                    for (id, name) in &chat_choices {
                        let selected = app.gb.cleanup_filter.chat.as_deref() == Some(id.as_str());
                        if ui.selectable_label(selected, name).clicked() {
                            app.gb.cleanup_filter.chat = Some(id.clone());
                            filter_changed = true;
                        }
                    }
                });
        });

        ui.add_space(4.0);
        theme::text(
            ui,
            gettext(locale, "Message types (leave all unchecked for all types):"),
            theme::medium(12.5),
            palette.secondary,
        );
        ui.horizontal_wrapped(|ui| {
            for (kind_key, label) in [
                ("text", "Text"),
                ("image", "Photos"),
                ("video", "Videos"),
                ("audio", "Audio"),
                ("document", "Documents"),
                ("sticker", "Stickers"),
            ] {
                let mut checked = app.gb.cleanup_filter.kinds.iter().any(|k| k == kind_key);
                if ui
                    .checkbox(&mut checked, gettext(locale, label).as_ref())
                    .changed()
                {
                    if checked {
                        app.gb.cleanup_filter.kinds.push(kind_key.to_owned());
                    } else {
                        app.gb.cleanup_filter.kinds.retain(|k| k != kind_key);
                    }
                    filter_changed = true;
                }
            }
        });

        ui.add_space(4.0);
        ui.horizontal(|ui| {
            theme::text(
                ui,
                gettext(locale, "Message age:"),
                theme::medium(12.5),
                palette.secondary,
            );
            let age_label = match app.gb.cleanup_filter.older_than_days {
                None => gettext(locale, "All"),
                Some(7) => gettext(locale, "Older than 7 days"),
                Some(30) => gettext(locale, "Older than 30 days"),
                Some(90) => gettext(locale, "Older than 90 days"),
                Some(365) => gettext(locale, "Older than 365 days"),
                Some(_) => gettext(locale, "Custom"),
            };
            egui::ComboBox::from_id_salt("gb-cleanup-age")
                .selected_text(age_label)
                .width(180.0)
                .show_ui(ui, |ui| {
                    for (days, lbl) in [
                        (None, "All"),
                        (Some(7), "Older than 7 days"),
                        (Some(30), "Older than 30 days"),
                        (Some(90), "Older than 90 days"),
                        (Some(365), "Older than 365 days"),
                    ] {
                        if ui
                            .selectable_label(
                                app.gb.cleanup_filter.older_than_days == days,
                                gettext(locale, lbl),
                            )
                            .clicked()
                        {
                            app.gb.cleanup_filter.older_than_days = days;
                            filter_changed = true;
                        }
                    }
                });
        });

        ui.add_space(4.0);
        if ui
            .checkbox(
                &mut app.gb.cleanup_filter.exclude_starred,
                gettext(locale, "Exclude starred").as_ref(),
            )
            .changed()
        {
            filter_changed = true;
        }
        if ui
            .checkbox(
                &mut app.gb.cleanup_filter.exclude_pinned,
                gettext(locale, "Exclude pinned").as_ref(),
            )
            .changed()
        {
            filter_changed = true;
        }
        if ui
            .checkbox(
                &mut app.gb.cleanup_filter.delete_media_files,
                gettext(locale, "Delete cached media files").as_ref(),
            )
            .changed()
        {
            filter_changed = true;
        }
        if ui
            .checkbox(
                &mut app.gb.cleanup_filter.prevent_replay,
                gettext(locale, "Prevent replay").as_ref(),
            )
            .changed()
        {
            filter_changed = true;
        }
    });

    if filter_changed {
        app.gb.cleanup_preview = None;
    }

    if let Some(preview) = &app.gb.cleanup_preview {
        ui.add_space(4.0);
        let mb = format!("{:.2}", preview.estimated_bytes as f64 / (1024.0 * 1024.0));
        Frame::new()
            .fill(palette.surface)
            .stroke(Stroke::new(1.0, palette.outline))
            .corner_radius(CornerRadius::same(8))
            .inner_margin(Margin::same(8))
            .show(ui, |ui| {
                theme::text(
                    ui,
                    gettext(
                        locale,
                        "Preview: {messages} message(s) • {media} media file(s) • {mb} MB",
                    )
                    .replace("{messages}", &preview.message_count.to_string())
                    .replace("{media}", &preview.media_count.to_string())
                    .replace("{mb}", &mb),
                    theme::medium(12.5),
                    palette.text,
                );
            });
    }

    if let Some(status) = &app.gb.cleanup_status {
        ui.add_space(4.0);
        theme::paragraph(ui, status, theme::regular(12.5), palette.accent);
    }

    ui.add_space(8.0);
    let mut trigger_preview = false;
    let mut trigger_execute = false;
    let mut close_dialog = false;
    ui.horizontal(|ui| {
        ui.add_enabled_ui(!busy, |ui| {
            if theme::soft_button(
                ui,
                &palette,
                Some(Icon::Eye),
                &gettext(locale, "Preview"),
                false,
            )
            .clicked()
            {
                trigger_preview = true;
            }
            if super::dialogs::danger_button(ui, app, &gettext(locale, "Clean now")).clicked() {
                trigger_execute = true;
            }
        });
        if busy {
            theme::spinner(ui, 16.0, palette.accent);
        }
        if theme::soft_button(ui, &palette, None, &gettext(locale, "Close"), false).clicked() {
            close_dialog = true;
        }
    });
    if trigger_preview {
        app.actions.push(Action::GbPreviewSelectiveCleanup);
    }
    if trigger_execute {
        app.actions.push(Action::GbExecuteSelectiveCleanup);
    }
    if close_dialog {
        app.dialog = None;
    }
}

fn show_backup_restore_dialog(app: &mut App, ui: &mut egui::Ui) {
    let locale = app.locale;
    let palette = app.palette;
    let busy = app.gb.backup_busy;

    theme::text(
        ui,
        gettext(locale, "Local backup & restore (.zfbackup)"),
        theme::semibold(16.0),
        palette.text,
    );
    theme::paragraph(
        ui,
        gettext(
            locale,
            "Export your settings, GB rules, chat archive, and optional stickers or cached media into a single .zfbackup file.",
        ),
        theme::regular(12.5),
        palette.secondary,
    );

    // Export section
    Frame::new()
        .fill(palette.surface)
        .stroke(Stroke::new(1.0, palette.outline))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(10))
        .show(ui, |ui| {
            theme::text(
                ui,
                gettext(locale, "Export .zfbackup"),
                theme::semibold(13.5),
                palette.text,
            );
            ui.add_enabled(
                !busy,
                egui::TextEdit::singleline(&mut app.gb.backup_passphrase)
                    .password(true)
                    .hint_text(gettext(locale, "Optional passphrase to encrypt backup…").as_ref())
                    .desired_width(f32::INFINITY)
                    .font(theme::regular(13.0))
                    .text_color(palette.text),
            );
            ui.horizontal_wrapped(|ui| {
                ui.add_enabled(
                    !busy,
                    egui::Checkbox::new(
                        &mut app.gb.backup_include_stickers,
                        gettext(locale, "Include stickers").as_ref(),
                    ),
                );
                ui.add_enabled(
                    !busy,
                    egui::Checkbox::new(
                        &mut app.gb.backup_include_media,
                        gettext(locale, "Include media").as_ref(),
                    ),
                );
            });
            ui.add_space(4.0);
            ui.add_enabled_ui(!busy, |ui| {
                if theme::pill_button(ui, &palette, &gettext(locale, "Export backup…"), true)
                    .clicked()
                {
                    app.actions.push(Action::GbExportBackup);
                }
            });
        });

    ui.add_space(6.0);

    // Restore section
    Frame::new()
        .fill(palette.surface)
        .stroke(Stroke::new(1.0, palette.outline))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(10))
        .show(ui, |ui| {
            theme::text(
                ui,
                gettext(locale, "Restore .zfbackup"),
                theme::semibold(13.5),
                palette.text,
            );
            theme::paragraph(
                ui,
                gettext(
                    locale,
                    "Enter the passphrase above if the backup is encrypted, then select a .zfbackup file to restore.",
                ),
                theme::regular(12.0),
                palette.secondary,
            );
            ui.add_space(4.0);
            ui.add_enabled_ui(!busy, |ui| {
                if theme::soft_button(
                    ui,
                    &palette,
                    Some(Icon::Archive),
                    &gettext(locale, "Restore from backup…"),
                    false,
                )
                .clicked()
                {
                    app.actions.push(Action::GbImportBackup);
                }
            });
        });

    if busy {
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            theme::spinner(ui, 16.0, palette.accent);
            theme::text(
                ui,
                gettext(locale, "Working on backup…"),
                theme::regular(12.5),
                palette.secondary,
            );
        });
    }
    if let Some(status) = &app.gb.backup_status {
        ui.add_space(4.0);
        theme::paragraph(ui, status, theme::regular(12.5), palette.accent);
    }

    ui.add_space(6.0);
    if theme::soft_button(ui, &palette, None, &gettext(locale, "Close"), false).clicked() {
        app.dialog = None;
    }
}

fn show_history_transfer_dialog(app: &mut App, ui: &mut egui::Ui) {
    let locale = app.locale;
    let palette = app.palette;
    let busy = app.gb.transfer_busy;
    let pass_ok = app.gb.transfer_passphrase.chars().count() >= 4;

    theme::text(
        ui,
        gettext(locale, "Device history transfer (.zftransfer)"),
        theme::semibold(16.0),
        palette.text,
    );
    Frame::new()
        .fill(palette.surface_active)
        .stroke(Stroke::new(1.0, palette.accent))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(8))
        .show(ui, |ui| {
            theme::paragraph(
                ui,
                gettext(
                    locale,
                    "Security note: session.db is never copied, keeping your end-to-end encryption keys safe across devices.",
                ),
                theme::regular(12.5),
                palette.text,
            );
        });

    ui.add_space(4.0);
    ui.add_enabled(
        !busy,
        egui::TextEdit::singleline(&mut app.gb.transfer_passphrase)
            .password(true)
            .hint_text(gettext(locale, "Transfer passphrase (at least 4 characters)…").as_ref())
            .desired_width(f32::INFINITY)
            .font(theme::regular(13.0))
            .text_color(palette.text),
    );
    if !pass_ok {
        theme::text(
            ui,
            gettext(
                locale,
                "Enter a passphrase of at least 4 characters to export or import.",
            ),
            theme::regular(11.5),
            palette.secondary,
        );
    }

    ui.add_space(4.0);
    Frame::new()
        .fill(palette.surface)
        .stroke(Stroke::new(1.0, palette.outline))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(10))
        .show(ui, |ui| {
            theme::text(
                ui,
                gettext(locale, "Export .zftransfer"),
                theme::semibold(13.5),
                palette.text,
            );
            ui.add_enabled(
                !busy,
                egui::Checkbox::new(
                    &mut app.gb.transfer_include_media,
                    gettext(locale, "Include media").as_ref(),
                ),
            );
            ui.add_space(4.0);
            ui.add_enabled_ui(!busy && pass_ok, |ui| {
                if theme::pill_button(ui, &palette, &gettext(locale, "Export history…"), true)
                    .clicked()
                {
                    app.actions.push(Action::GbExportTransfer);
                }
            });
        });

    ui.add_space(6.0);
    Frame::new()
        .fill(palette.surface)
        .stroke(Stroke::new(1.0, palette.outline))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(10))
        .show(ui, |ui| {
            theme::text(
                ui,
                gettext(locale, "Merge import .zftransfer"),
                theme::semibold(13.5),
                palette.text,
            );
            theme::paragraph(
                ui,
                gettext(
                    locale,
                    "Merges chats and messages from another device without overwriting newer local messages.",
                ),
                theme::regular(12.0),
                palette.secondary,
            );
            ui.add_space(4.0);
            ui.add_enabled_ui(!busy && pass_ok, |ui| {
                if theme::soft_button(
                    ui,
                    &palette,
                    Some(Icon::Smartphone),
                    &gettext(locale, "Import history…"),
                    false,
                )
                .clicked()
                {
                    app.actions.push(Action::GbImportTransfer);
                }
            });
        });

    if busy {
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            theme::spinner(ui, 16.0, palette.accent);
            theme::text(
                ui,
                gettext(locale, "Transferring history…"),
                theme::regular(12.5),
                palette.secondary,
            );
        });
    }
    if let Some(status) = &app.gb.transfer_status {
        ui.add_space(4.0);
        theme::paragraph(ui, status, theme::regular(12.5), palette.accent);
    }

    ui.add_space(6.0);
    if theme::soft_button(ui, &palette, None, &gettext(locale, "Close"), false).clicked() {
        app.dialog = None;
    }
}

fn show_downloads_dialog(app: &mut App, ui: &mut egui::Ui) {
    let locale = app.locale;
    let palette = app.palette;

    ui.horizontal(|ui| {
        theme::text(
            ui,
            gettext(locale, "Download manager"),
            theme::semibold(16.0),
            palette.text,
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let paused = app.settings.gb.download_rules.paused;
            let (icon, lbl) = if paused {
                (Icon::Play, gettext(locale, "Resume downloads"))
            } else {
                (Icon::Pause, gettext(locale, "Pause all downloads"))
            };
            if theme::soft_button(ui, &palette, Some(icon), &lbl, paused).clicked() {
                app.actions.push(Action::GbPauseDownloads(!paused));
            }
        });
    });

    // Auto-download rules
    let mut rules_changed = false;
    Frame::new()
        .fill(palette.surface)
        .stroke(Stroke::new(1.0, palette.outline))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(10))
        .show(ui, |ui| {
            theme::text(
                ui,
                gettext(locale, "Auto-download media types"),
                theme::medium(13.0),
                palette.text,
            );
            ui.horizontal_wrapped(|ui| {
                let rules = &mut app.settings.gb.download_rules;
                rules_changed |= ui
                    .checkbox(&mut rules.auto_photos, gettext(locale, "Photos").as_ref())
                    .changed();
                rules_changed |= ui
                    .checkbox(&mut rules.auto_audio, gettext(locale, "Audio").as_ref())
                    .changed();
                rules_changed |= ui
                    .checkbox(&mut rules.auto_videos, gettext(locale, "Videos").as_ref())
                    .changed();
                rules_changed |= ui
                    .checkbox(
                        &mut rules.auto_documents,
                        gettext(locale, "Documents").as_ref(),
                    )
                    .changed();
                rules_changed |= ui
                    .checkbox(
                        &mut rules.auto_stickers,
                        gettext(locale, "Stickers").as_ref(),
                    )
                    .changed();
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                theme::text(
                    ui,
                    gettext(locale, "Max auto-download (MB):"),
                    theme::regular(12.5),
                    palette.secondary,
                );
                rules_changed |= ui
                    .add(
                        egui::Slider::new(&mut app.settings.gb.download_rules.max_auto_mb, 1..=512)
                            .suffix(" MB"),
                    )
                    .changed();
            });
            ui.horizontal(|ui| {
                theme::text(
                    ui,
                    gettext(locale, "Max concurrent downloads:"),
                    theme::regular(12.5),
                    palette.secondary,
                );
                rules_changed |= ui
                    .add(egui::Slider::new(
                        &mut app.settings.gb.download_rules.max_concurrent,
                        1..=8,
                    ))
                    .changed();
            });
        });
    if rules_changed {
        app.actions.push(Action::GbSyncSettings);
    }

    ui.add_space(6.0);
    let downloads = app.gb.active_downloads.clone();
    theme::text(
        ui,
        gettext(locale, "Active downloads ({count})")
            .replace("{count}", &downloads.len().to_string()),
        theme::medium(13.0),
        palette.text,
    );
    if downloads.is_empty() {
        theme::text(
            ui,
            gettext(locale, "No active or queued downloads."),
            theme::regular(12.5),
            palette.dim,
        );
    } else {
        egui::ScrollArea::vertical()
            .id_salt("gb-active-downloads")
            .max_height(220.0)
            .show(ui, |ui| {
                for item in &downloads {
                    let size_lbl = format_download_bytes(item.size);
                    let status_lbl = if item.queued {
                        gettext(locale, "Queued").into_owned()
                    } else {
                        format!("{}%", item.percent.min(100))
                    };
                    Frame::new()
                        .fill(palette.surface)
                        .stroke(Stroke::new(1.0, palette.outline))
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(Margin::same(8))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                theme::text(ui, &item.name, theme::medium(12.5), palette.text);
                                theme::text(
                                    ui,
                                    format!("• {size_lbl} • {status_lbl}"),
                                    theme::regular(11.5),
                                    palette.secondary,
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if theme::soft_button(
                                            ui,
                                            &palette,
                                            Some(Icon::X),
                                            &gettext(locale, "Cancel"),
                                            false,
                                        )
                                        .clicked()
                                        {
                                            app.actions.push(Action::GbCancelDownload {
                                                chat: item.chat.clone(),
                                                message: item.message.clone(),
                                                card: item.card,
                                            });
                                        }
                                    },
                                );
                            });
                            ui.add(
                                egui::ProgressBar::new((item.percent.min(100) as f32) / 100.0)
                                    .desired_height(6.0),
                            );
                        });
                    ui.add_space(4.0);
                }
            });
    }

    ui.add_space(6.0);
    if theme::soft_button(ui, &palette, None, &gettext(locale, "Close"), false).clicked() {
        app.dialog = None;
    }
}

fn format_download_bytes(bytes: u64) -> String {
    const KIB: f64 = 1024.0;
    const MIB: f64 = 1024.0 * 1024.0;
    const GIB: f64 = 1024.0 * 1024.0 * 1024.0;
    let b = bytes as f64;
    if b >= GIB {
        format!("{:.2} GB", b / GIB)
    } else if b >= MIB {
        format!("{:.1} MB", b / MIB)
    } else if b >= KIB {
        format!("{:.0} KB", b / KIB)
    } else {
        format!("{bytes} B")
    }
}

fn show_broadcast_dialog(app: &mut App, ui: &mut egui::Ui) {
    let locale = app.locale;
    let palette = app.palette;
    theme::text(
        ui,
        gettext(app.locale, "Broadcast / Bulk send"),
        theme::semibold(16.0),
        palette.text,
    );
    theme::text(
        ui,
        gettext(
            app.locale,
            "Choose the target chats and write your message once.",
        ),
        theme::regular(12.5),
        palette.secondary,
    );
    ui.add(
        egui::TextEdit::singleline(&mut app.gb.draft_broadcast_search)
            .hint_text(gettext(app.locale, "Filter chats…").as_ref())
            .desired_width(f32::INFINITY)
            .font(theme::regular(13.0))
            .text_color(palette.text),
    );
    let needle = app.gb.draft_broadcast_search.trim().to_lowercase();
    let chats: Vec<(String, String)> = app
        .chats
        .iter()
        .filter(|c| !c.is_channel())
        .map(|c| (c.id.clone(), app.chat_title(c)))
        .filter(|(_, name)| needle.is_empty() || name.to_lowercase().contains(&needle))
        .collect();
    egui::ScrollArea::vertical()
        .max_height(200.0)
        .show(ui, |ui| {
            for (id, name) in &chats {
                let mut checked = app.gb.draft_broadcast_targets.contains(id);
                if ui.checkbox(&mut checked, name).changed() {
                    if checked {
                        app.gb.draft_broadcast_targets.insert(id.clone());
                    } else {
                        app.gb.draft_broadcast_targets.remove(id);
                    }
                }
            }
        });
    ui.add(
        egui::TextEdit::multiline(&mut app.gb.draft_broadcast_text)
            .hint_text(gettext(app.locale, "Type the message to broadcast…").as_ref())
            .desired_width(f32::INFINITY)
            .desired_rows(3)
            .font(theme::regular(13.0))
            .text_color(palette.text),
    );
    let selected = app.gb.draft_broadcast_targets.len();
    ui.horizontal(|ui| {
        if theme::pill_button(
            ui,
            &palette,
            &gettext(locale, "Send to {count}").replace("{count}", &selected.to_string()),
            true,
        )
        .clicked()
        {
            app.actions.push(Action::GbSendBroadcast);
        }
        if theme::soft_button(
            ui,
            &palette,
            None,
            &gettext(app.locale, "Clear selection"),
            false,
        )
        .clicked()
        {
            app.gb.draft_broadcast_targets.clear();
        }
        if theme::soft_button(ui, &palette, None, &gettext(app.locale, "Cancel"), false).clicked() {
            app.dialog = None;
        }
    });
}

fn show_schedule_dialog(app: &mut App, ui: &mut egui::Ui, chat: &str) {
    let locale = app.locale;
    let palette = app.palette;
    let name = app
        .chat(chat)
        .map(|c| app.chat_title(c))
        .unwrap_or_else(|| app.display_name(chat));
    theme::text(
        ui,
        gettext(locale, "Schedule message for {name}").replace("{name}", &name),
        theme::semibold(16.0),
        palette.text,
    );
    ui.add(
        egui::TextEdit::multiline(&mut app.gb.draft_sched_text)
            .hint_text(gettext(app.locale, "Message to send…").as_ref())
            .desired_width(f32::INFINITY)
            .desired_rows(3)
            .font(theme::regular(13.0))
            .text_color(palette.text),
    );
    ui.horizontal_wrapped(|ui| {
        theme::text(
            ui,
            gettext(app.locale, "Send in:"),
            theme::regular(12.5),
            palette.secondary,
        );
        ui.add(
            egui::DragValue::new(&mut app.gb.draft_sched_minutes)
                .range(1..=10_080)
                .suffix(" min"),
        );
        for (lbl, mins) in [("5m", 5), ("15m", 15), ("1h", 60), ("24h", 1440)] {
            if ui.small_button(lbl).clicked() {
                app.gb.draft_sched_minutes = mins;
            }
        }
    });
    ui.horizontal(|ui| {
        if theme::pill_button(ui, &palette, &gettext(app.locale, "Schedule"), true).clicked() {
            let text = std::mem::take(&mut app.gb.draft_sched_text);
            let delay = i64::from(app.gb.draft_sched_minutes.max(1)) * 60;
            app.actions.push(Action::GbAddScheduled {
                chat: chat.to_owned(),
                text,
                delay_secs: delay,
            });
        }
        if theme::soft_button(ui, &palette, None, &gettext(app.locale, "Cancel"), false).clicked() {
            app.dialog = None;
        }
    });
}

fn show_chat_wallpaper_dialog(app: &mut App, ui: &mut egui::Ui, chat: &str) {
    let locale = app.locale;
    let palette = app.palette;
    let name = app
        .chat(chat)
        .map(|c| app.chat_title(c))
        .unwrap_or_else(|| app.display_name(chat));
    theme::text(
        ui,
        gettext(locale, "Wallpaper: {name}").replace("{name}", &name),
        theme::semibold(16.0),
        palette.text,
    );
    let current = app
        .settings
        .gb
        .chat_wallpaper(&app.account().id, chat)
        .cloned();
    let current_img = current.as_ref().and_then(|c| c.image.clone());
    ui.horizontal_wrapped(|ui| {
        if theme::soft_button(
            ui,
            &palette,
            Some(Icon::Image),
            &gettext(app.locale, "Choose image…"),
            false,
        )
        .clicked()
        {
            app.actions
                .push(Action::GbPickChatWallpaperImage(chat.to_owned()));
        }
        if current.is_some()
            && theme::soft_button(
                ui,
                &palette,
                Some(Icon::X),
                &gettext(app.locale, "Reset to default"),
                false,
            )
            .clicked()
        {
            app.actions.push(Action::GbSetChatWallpaper {
                chat: chat.to_owned(),
                color: None,
                image: None,
            });
        }
    });
    if let Some(path) = &current_img {
        theme::text(
            ui,
            gettext(locale, "Current image: {path}").replace("{path}", &path.display().to_string()),
            theme::regular(11.5),
            palette.secondary,
        );
    }
    ui.add_space(4.0);
    theme::text(
        ui,
        gettext(app.locale, "Or choose a color:"),
        theme::medium(12.5),
        palette.secondary,
    );
    egui::ScrollArea::vertical()
        .max_height(210.0)
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                for &color in WallpaperColor::choices(palette.dark) {
                    let c32 = color.color32(&palette);
                    let selected = current.as_ref().and_then(|c| c.color) == Some(color);
                    let (rect, resp) =
                        ui.allocate_exact_size(Vec2::splat(30.0), egui::Sense::click());
                    ui.painter().rect_filled(rect, CornerRadius::same(6), c32);
                    ui.painter().rect_stroke(
                        rect,
                        CornerRadius::same(6),
                        Stroke::new(
                            if selected { 2.5 } else { 1.0 },
                            if selected {
                                palette.accent
                            } else {
                                palette.outline
                            },
                        ),
                        egui::StrokeKind::Inside,
                    );
                    if resp.on_hover_text(color.label()).clicked() {
                        app.actions.push(Action::GbSetChatWallpaper {
                            chat: chat.to_owned(),
                            color: Some(color),
                            image: None,
                        });
                    }
                }
            });
        });
    ui.add_space(4.0);
    if theme::soft_button(ui, &palette, None, &gettext(app.locale, "Close"), false).clicked() {
        app.dialog = None;
    }
}
