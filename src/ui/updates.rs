//! The Updates page: the account's status ("story") updates, newest first,
//! and the viewer and composer beside them.
//!
//! Statuses live for 24 hours. The worker files them in the archive and the
//! page reads one list per poster: a ring marks a poster with something new,
//! and opening one marks their posts viewed here and on WhatsApp.

use egui::{
    Align, Color32, CornerRadius, Frame, Key, Layout, Margin, Rect, RichText, Sense, Stroke, Vec2,
    pos2, vec2,
};

use crate::app::App;
use crate::gb::StatusAudienceMode;
use crate::i18n::{Locale, gettext};
use crate::model::{Action, ChatId, Content, STATUS_LIFE_SECS, StatusUpdate};
use crate::theme::{self, Icon, Palette};
use crate::ui::widgets;

/// The backgrounds a text status can be posted on, as 0xAARRGGBB.
pub const BACKGROUNDS: [u32; 6] = [
    0xFF1E6E4F, 0xFF1F3A5F, 0xFF5B2A6E, 0xFF7A2E1D, 0xFF2E4A2E, 0xFF3A3A3A,
];

/// The name of a background, in the reader's language, for the swatches'
/// accessible names. Each name is its own literal, so extraction finds it.
fn background_name(locale: Locale, background: u32) -> std::borrow::Cow<'static, str> {
    match BACKGROUNDS.iter().position(|known| *known == background) {
        Some(0) => gettext(locale, "Green"),
        Some(1) => gettext(locale, "Blue"),
        Some(2) => gettext(locale, "Purple"),
        Some(3) => gettext(locale, "Red"),
        Some(4) => gettext(locale, "Olive"),
        Some(5) => gettext(locale, "Gray"),
        _ => gettext(locale, "Color"),
    }
}

/// A background as a colour.
fn background_color(background: u32) -> Color32 {
    let [alpha, red, green, blue] = background.to_be_bytes();
    Color32::from_rgba_unmultiplied(red, green, blue, alpha)
}

const STAGE_BG: Color32 = Color32::from_rgb(12, 16, 20);
const STAGE_CARD_BG: Color32 = Color32::from_rgb(18, 23, 28);
const STORY_SECS: f32 = 6.0;
const PAD: f32 = 20.0;
const GAP: f32 = 12.0;
const CONTROLS: f32 = 36.0;
const CARD_RADIUS: u8 = 10;

/// Asks for a repaint when the next status reaches its 24 hours, so an open
/// Updates page drops it without waiting for another event.
fn schedule_expiry(ctx: &egui::Context, statuses: &[StatusUpdate]) {
    let now = crate::util::now();
    if let Some(next) = statuses
        .iter()
        .filter(|status| status.is_live(now))
        .map(|status| status.timestamp + STATUS_LIFE_SECS)
        .min()
    {
        ctx.request_repaint_after(std::time::Duration::from_secs((next - now).max(1) as u64));
    }
}

/// One poster's run of statuses, oldest first, with their newest time.
#[derive(Clone, Debug)]
pub struct Group {
    pub sender: ChatId,
    pub name: String,
    pub statuses: Vec<StatusUpdate>,
}

impl Group {
    /// The newest time in the run.
    pub fn latest(&self) -> i64 {
        self.statuses
            .last()
            .map(|status| status.timestamp)
            .unwrap_or(0)
    }

    /// Whether these are our own posts.
    pub fn ours(&self) -> bool {
        self.statuses.iter().any(|status| status.from_me)
    }

    /// The name the list and the viewer give the poster: ours are "My
    /// status", as on the phone.
    pub fn title(&self, locale: Locale) -> String {
        if self.ours() {
            gettext(locale, "My status").into_owned()
        } else {
            self.name.clone()
        }
    }

    /// How many posts this device has not shown yet.
    pub fn unseen(&self) -> usize {
        self.statuses.iter().filter(|status| !status.viewed).count()
    }
}

/// Groups the statuses still inside their 24 hours by poster: ours first,
/// then the rest by their newest post, each run oldest first so the viewer
/// plays them in order.
pub fn grouped(statuses: &[StatusUpdate]) -> Vec<Group> {
    let now = crate::util::now();
    let mut groups: Vec<Group> = Vec::new();
    for status in statuses.iter().filter(|status| status.is_live(now)) {
        match groups
            .iter_mut()
            .find(|group| group.sender == status.sender)
        {
            Some(group) => group.statuses.push(status.clone()),
            None => groups.push(Group {
                sender: status.sender.clone(),
                name: status.display_name(),
                statuses: vec![status.clone()],
            }),
        }
    }
    for group in &mut groups {
        group.statuses.sort_by_key(|status| status.timestamp);
    }
    groups.sort_by(|left, right| {
        right
            .ours()
            .cmp(&left.ours())
            .then_with(|| right.latest().cmp(&left.latest()))
    });
    groups
}

/// Names are resolved when drawn, so contact changes also reach posts that
/// were filed earlier. Keep the archived label when there is no saved name.
fn groups_for_app(app: &App) -> Vec<Group> {
    let mut groups = grouped(&app.statuses);
    for group in &mut groups {
        if !group.ours()
            && let Some(name) = app
                .contacts
                .get(&group.sender)
                .and_then(|contact| contact.full_name.as_ref())
                .filter(|name| !name.trim().is_empty())
        {
            group.name.clone_from(name);
        }
    }
    groups
}

/// Stable id of a poster's row, for tests.
pub fn row_id(sender: &str) -> egui::Id {
    egui::Id::unique(("status-row", sender))
}

pub fn list(app: &mut App, ui: &mut egui::Ui) {
    let palette = app.palette;
    let locale = app.locale;
    schedule_expiry(ui.ctx(), &app.statuses);
    let groups = groups_for_app(app);
    let mut actions = Vec::new();
    ui.spacing_mut().item_spacing.y = 0.0;
    let anonymous = app.settings.gb.anonymous_status_view
        || app.settings.gb.ghost_mode
        || app.settings.gb.hide_second_tick;
    if anonymous {
        Frame::NONE
            .inner_margin(Margin {
                left: 14,
                right: 14,
                top: 4,
                bottom: 6,
            })
            .show(ui, |ui| {
                Frame::new()
                    .fill(palette.accent.gamma_multiply(0.14))
                    .corner_radius(CornerRadius::same(6))
                    .inner_margin(Margin::symmetric(8, 5))
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.horizontal(|ui| {
                            theme::icon(ui, Icon::EyeOff, 13.0, palette.accent);
                            theme::text(
                                ui,
                                gettext(locale, "Anonymous viewing active"),
                                theme::medium(11.5),
                                palette.accent,
                            );
                        });
                    });
            });
    }
    let area = egui::ScrollArea::vertical()
        .id_salt("status-list")
        .auto_shrink([false, false]);
    let show_list = |ui: &mut egui::Ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        if groups.is_empty() {
            let (title, body) = if app.statuses_loaded {
                (
                    gettext(app.locale, "No updates"),
                    gettext(
                        app.locale,
                        "Status updates from your contacts, and the ones you post, appear here for 24 hours.",
                    ),
                )
            } else {
                (
                    gettext(app.locale, "Loading…"),
                    gettext(app.locale, "Reading this account's status updates."),
                )
            };
            Frame::new()
                .inner_margin(Margin::symmetric(24, 0))
                .show(ui, |ui| {
                    widgets::empty_state(
                        ui,
                        &palette,
                        Icon::CircleDashed,
                        title.as_ref(),
                        body.as_ref(),
                    );
                });
            return;
        }
        for group in &groups {
            row(app, ui, group, &mut actions);
        }
    };
    #[cfg(test)]
    {
        let output = area.show(ui, show_list);
        ui.ctx().data_mut(|data| {
            data.insert_temp(egui::Id::unique("status-scroll-rect"), output.inner_rect);
        });
    }
    #[cfg(not(test))]
    area.show(ui, show_list);
    app.actions.extend(actions);
}

fn row_summary(app: &App, locale: Locale, group: &Group) -> String {
    if group.ours() {
        let views = group
            .statuses
            .last()
            .and_then(|status| app.gb.statuses.iter().find(|entry| entry.id == status.id))
            .map_or(0, |entry| entry.viewers.len());
        let views_txt = gettext(locale, "Viewed by {count}").replace("{count}", &views.to_string());
        if group.statuses.len() <= 1 {
            return views_txt;
        }
        let summary = gettext(locale, "{count} updates")
            .replace("{count}", &group.statuses.len().to_string());
        return format!("{summary} · {views_txt}");
    }
    let count = group.statuses.len();
    let summary = if count == 1 {
        gettext(locale, "1 update").into_owned()
    } else {
        gettext(locale, "{count} updates").replace("{count}", &count.to_string())
    };
    match group.unseen() {
        0 => summary,
        unseen => format!(
            "{summary} · {}",
            gettext(locale, "{count} new").replace("{count}", &unseen.to_string())
        ),
    }
}

fn row(app: &mut App, ui: &mut egui::Ui, group: &Group, actions: &mut Vec<Action>) {
    use super::chats::row_layout as layout;
    let palette = app.palette;
    let locale = app.locale;
    let selected =
        app.status_viewer.as_deref() == Some(group.sender.as_str()) && !app.status_composing;
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(width, theme::ROW_HEIGHT), Sense::hover());
    let response = ui
        .interact(rect, row_id(&group.sender), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    theme::reveal_focus(&response);
    let unseen = group.unseen() > 0;
    let stamp = crate::util::chat_stamp(locale, group.latest());
    let summary = row_summary(app, locale, group);
    let name = group.title(locale);
    let spoken = format!("{name}, {summary}, {stamp}");
    response.widget_info(|| {
        egui::WidgetInfo::selected(
            egui::Role::Button,
            ui.is_enabled(),
            selected,
            spoken.as_str(),
        )
    });
    if response.clicked() {
        actions.push(Action::OpenStatusSender(group.sender.clone()));
    }
    if !ui.is_rect_visible(rect) {
        return;
    }
    if selected {
        widgets::row_highlight(ui, &palette, rect, palette.surface_active);
    } else if response.hovered() {
        widgets::row_highlight(ui, &palette, rect, palette.surface_hover);
    }
    let avatar_rect = Rect::from_center_size(
        pos2(rect.left() + layout::AVATAR_CENTER, rect.center().y),
        Vec2::splat(layout::AVATAR),
    );
    let picture = app.avatar(&group.sender);
    widgets::paint_avatar(
        ui,
        &palette,
        avatar_rect,
        &group.name,
        &group.sender,
        picture.as_deref(),
    );
    ui.painter().circle_stroke(
        avatar_rect.center(),
        layout::AVATAR / 2.0 + RING_GAP + RING_WIDTH / 2.0,
        (
            RING_WIDTH,
            if unseen {
                palette.accent
            } else {
                palette.outline
            },
        ),
    );
    let has_deleted = group.statuses.iter().any(|status| {
        app.gb
            .statuses
            .iter()
            .any(|entry| entry.id == status.id && entry.deleted_by_sender)
    });
    if has_deleted {
        ui.painter().circle_filled(
            pos2(avatar_rect.right() - 2.0, avatar_rect.bottom() - 2.0),
            4.5,
            palette.danger,
        );
    }
    let left = rect.left() + layout::TEXT_LEFT;
    let right = rect.right() - layout::RIGHT_INSET;
    let (stamp_color, line_color) = if unseen {
        (palette.accent, palette.secondary)
    } else {
        (palette.dim, palette.dim)
    };
    let stamp = ui
        .painter()
        .layout_no_wrap(stamp, theme::regular(layout::STAMP_SIZE), stamp_color);
    let name_top = rect.top() + layout::NAME_TOP;
    ui.painter().galley(
        pos2(right - stamp.size().x, name_top + 1.0),
        stamp.clone(),
        stamp_color,
    );
    let name_font = if unseen {
        theme::semibold(layout::NAME_SIZE)
    } else {
        theme::medium(layout::NAME_SIZE)
    };
    let name_width = (right - stamp.size().x - 8.0 - left).max(0.0);
    widgets::line(ui, &name, name_font, palette.text, name_width, 1).paint(
        ui,
        pos2(left, name_top),
        palette.text,
    );
    widgets::line(
        ui,
        &summary,
        theme::regular(layout::LINE_SIZE),
        line_color,
        (right - left).max(0.0),
        1,
    )
    .paint(ui, pos2(left, rect.top() + layout::LINE_TOP), line_color);
}

/// The ring around a poster's picture: its width, and its gap to the picture.
const RING_WIDTH: f32 = 2.0;
const RING_GAP: f32 = 2.0;

/// The pane beside the list: the viewer, the composer, or what Updates is.
pub fn show(app: &mut App, ui: &mut egui::Ui) {
    schedule_expiry(ui.ctx(), &app.statuses);
    // The header and the body meet with no gap: the body keeps its own room.
    ui.spacing_mut().item_spacing.y = 0.0;
    if app.status_composing {
        composer(app, ui);
    } else if let Some(sender) = app.status_viewer.clone() {
        viewer(app, ui, &sender);
    } else {
        let palette = app.palette;
        widgets::empty_state(
            ui,
            &palette,
            Icon::CircleDashed,
            gettext(app.locale, "Updates").as_ref(),
            gettext(
                app.locale,
                "Click a person to see their status. Updates disappear after 24 hours.",
            )
            .as_ref(),
        );
    }
}

/// Where the pane's header was last laid out, for layout tests.
pub(crate) fn header_rect_id() -> egui::Id {
    egui::Id::unique("updates-header")
}

/// The pane's header, as tall as the chat header and laid out as it is: a
/// picture when the pane shows a person's posts, the title with a line
/// under it, and Close at the right. Returns whether Close was clicked.
fn header(
    app: &mut App,
    ui: &mut egui::Ui,
    person: Option<(&str, &str)>,
    title: &str,
    subtitle: Option<&str>,
) -> bool {
    let palette = app.palette;
    let mut close = false;
    let rect = Frame::new()
        .fill(palette.panel)
        .inner_margin(Margin::symmetric(14, 8))
        .show(ui, |ui| {
            let room = super::pane::caption_header(ui, vec2(14.0, 8.0));
            ui.horizontal(|ui| {
                ui.set_min_height(super::conversation::HEADER_ROW);
                ui.add_space(room.left);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.add_space(room.right);
                    close = theme::icon_button(
                        ui,
                        Icon::X,
                        18.0,
                        palette.secondary,
                        palette.text,
                        gettext(app.locale, "Close").as_ref(),
                    )
                    .clicked();
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        if let Some((name, id)) = person {
                            let picture = app.avatar(id);
                            widgets::avatar(ui, &palette, name, id, 40.0, picture.as_deref());
                            ui.add_space(4.0);
                        }
                        let width = ui.available_width().max(1.0);
                        ui.allocate_ui_with_layout(
                            vec2(width, 40.0),
                            match subtitle {
                                // The name and the line under it align with
                                // the picture's edges, as the chat header's.
                                Some(_) => Layout::top_down(Align::Min),
                                None => Layout::left_to_right(Align::Center),
                            },
                            |ui| match subtitle {
                                Some(subtitle) => {
                                    widgets::rich_text(
                                        ui,
                                        title,
                                        theme::semibold(15.0),
                                        palette.text,
                                    );
                                    ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                                        widgets::rich_text(
                                            ui,
                                            subtitle,
                                            theme::regular(12.5),
                                            palette.secondary,
                                        );
                                    });
                                }
                                None => {
                                    widgets::rich_text(
                                        ui,
                                        title,
                                        theme::semibold(17.0),
                                        palette.text,
                                    );
                                }
                            },
                        );
                    });
                });
            });
        })
        .response
        .rect;
    ui.ctx()
        .data_mut(|data| data.insert_temp(header_rect_id(), rect));
    // The hairline sits inside the header, as the chat header's does. A
    // vibrant chat header has none, so this one has none either.
    if !palette.vibrant() {
        ui.painter().rect_filled(
            Rect::from_x_y_ranges(rect.x_range(), (rect.bottom() - 1.0)..=rect.bottom()),
            0.0,
            palette.outline,
        );
    }
    close
}

fn body_with_fill(fill: Color32, ui: &mut egui::Ui, contents: impl FnOnce(&mut egui::Ui)) {
    Frame::new()
        .fill(fill)
        .inner_margin(Margin::same(PAD as i8))
        .show(ui, |ui| {
            let size = ui.available_size();
            ui.set_min_size(size);
            ui.set_max_size(size);
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            contents(ui);
        });
}

fn body(palette: &Palette, ui: &mut egui::Ui, contents: impl FnOnce(&mut egui::Ui)) {
    body_with_fill(palette.panel, ui, contents);
}

pub(crate) fn card_rect_id() -> egui::Id {
    egui::Id::unique("updates-card")
}

struct ViewerHeaderState<'a> {
    group: &'a Group,
    title: &'a str,
    stamp: &'a str,
    anonymous: bool,
    deleted_by_sender: bool,
    watching: bool,
    downloadable: bool,
    paused: bool,
}

struct ViewerHeaderEvents {
    close: bool,
    toggle_pause: bool,
    download: bool,
    toggle_watch: bool,
}

fn viewer_header(
    app: &mut App,
    ui: &mut egui::Ui,
    state: &ViewerHeaderState<'_>,
) -> ViewerHeaderEvents {
    let palette = app.palette;
    let locale = app.locale;
    let narrow = super::narrow(ui.ctx());
    let mut events = ViewerHeaderEvents {
        close: false,
        toggle_pause: false,
        download: false,
        toggle_watch: false,
    };
    let rect = Frame::new()
        .fill(STAGE_BG)
        .inner_margin(Margin::symmetric(14, 8))
        .show(ui, |ui| {
            let room = super::pane::caption_header(ui, vec2(14.0, 8.0));
            ui.horizontal(|ui| {
                ui.set_min_height(super::conversation::HEADER_ROW);
                ui.add_space(room.left);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.add_space(room.right);
                    events.close = theme::icon_button(
                        ui,
                        Icon::X,
                        18.0,
                        Color32::from_white_alpha(200),
                        Color32::WHITE,
                        gettext(locale, "Close").as_ref(),
                    )
                    .clicked();
                    let pause_tip = if state.paused {
                        gettext(locale, "Resume")
                    } else {
                        gettext(locale, "Pause")
                    };
                    events.toggle_pause = theme::icon_button(
                        ui,
                        if state.paused {
                            Icon::Play
                        } else {
                            Icon::Pause
                        },
                        17.0,
                        Color32::from_white_alpha(200),
                        Color32::WHITE,
                        pause_tip.as_ref(),
                    )
                    .clicked();
                    if state.downloadable {
                        events.download = theme::icon_button(
                            ui,
                            Icon::Download,
                            17.0,
                            Color32::from_white_alpha(200),
                            Color32::WHITE,
                            gettext(locale, "Download status").as_ref(),
                        )
                        .clicked();
                    }
                    if !state.group.ours() {
                        let bell_tip = if state.watching {
                            gettext(locale, "Stop watching this contact's statuses")
                        } else {
                            gettext(locale, "Notify when this contact posts a status")
                        };
                        events.toggle_watch = theme::icon_button(
                            ui,
                            if state.watching {
                                Icon::Bell
                            } else {
                                Icon::BellOff
                            },
                            16.0,
                            if state.watching {
                                palette.accent
                            } else {
                                Color32::from_white_alpha(190)
                            },
                            Color32::WHITE,
                            bell_tip.as_ref(),
                        )
                        .clicked();
                    }
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        if narrow
                            && theme::icon_button(
                                ui,
                                Icon::ChevronLeft,
                                20.0,
                                Color32::WHITE,
                                Color32::WHITE,
                                gettext(locale, "Back").as_ref(),
                            )
                            .clicked()
                        {
                            events.close = true;
                        }
                        let picture = app.avatar(&state.group.sender);
                        widgets::avatar(
                            ui,
                            &palette,
                            &state.group.name,
                            &state.group.sender,
                            40.0,
                            picture.as_deref(),
                        );
                        ui.add_space(4.0);
                        let width = ui.available_width().max(1.0);
                        ui.allocate_ui_with_layout(
                            vec2(width, 40.0),
                            Layout::top_down(Align::Min),
                            |ui| {
                                ui.set_max_height(40.0);
                                ui.horizontal(|ui| {
                                    let spacing = ui.spacing().item_spacing.x;
                                    let anon_label =
                                        state.anonymous.then(|| gettext(locale, "Anonymous"));
                                    let deleted_label = state
                                        .deleted_by_sender
                                        .then(|| gettext(locale, "Deleted by sender"));
                                    let pill_width = |ui: &egui::Ui, label: &str| {
                                        let text_w = ui
                                            .painter()
                                            .layout_no_wrap(
                                                label.to_owned(),
                                                theme::medium(10.5),
                                                Color32::WHITE,
                                            )
                                            .size()
                                            .x;
                                        text_w + 14.0 + spacing
                                    };
                                    let mut badges_w = 0.0;
                                    if let Some(label) = anon_label.as_deref() {
                                        badges_w += pill_width(ui, label);
                                    }
                                    if let Some(label) = deleted_label.as_deref() {
                                        badges_w += pill_width(ui, label);
                                    }
                                    let title_max_w = (ui.available_width() - badges_w).max(1.0);
                                    widgets::line(
                                        ui,
                                        state.title,
                                        theme::semibold(15.0),
                                        Color32::WHITE,
                                        title_max_w,
                                        1,
                                    )
                                    .show(ui, Color32::WHITE);
                                    if let Some(label) = anon_label {
                                        Frame::new()
                                            .fill(palette.accent.gamma_multiply(0.28))
                                            .corner_radius(CornerRadius::same(10))
                                            .inner_margin(Margin::symmetric(6, 1))
                                            .show(ui, |ui| {
                                                theme::text(
                                                    ui,
                                                    label,
                                                    theme::medium(10.5),
                                                    Color32::from_rgb(160, 245, 195),
                                                );
                                            });
                                    }
                                    if let Some(label) = deleted_label {
                                        Frame::new()
                                            .fill(palette.danger.gamma_multiply(0.32))
                                            .corner_radius(CornerRadius::same(10))
                                            .inner_margin(Margin::symmetric(6, 1))
                                            .show(ui, |ui| {
                                                theme::text(
                                                    ui,
                                                    label,
                                                    theme::medium(10.5),
                                                    Color32::from_rgb(255, 185, 185),
                                                );
                                            });
                                    }
                                });
                                ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                                    widgets::rich_text(
                                        ui,
                                        state.stamp,
                                        theme::regular(12.5),
                                        Color32::from_white_alpha(180),
                                    );
                                });
                            },
                        );
                    });
                });
            });
        })
        .response
        .rect;
    ui.ctx()
        .data_mut(|data| data.insert_temp(header_rect_id(), rect));
    ui.painter().rect_filled(
        Rect::from_x_y_ranges(rect.x_range(), (rect.bottom() - 1.0)..=rect.bottom()),
        0.0,
        Color32::from_white_alpha(24),
    );
    events
}

fn status_media_path<'a>(
    status: &'a StatusUpdate,
    gb_entry: Option<&'a crate::gb::StatusEntry>,
) -> Option<&'a std::path::Path> {
    status
        .content
        .media()
        .and_then(|media| media.path.as_deref())
        .filter(|path| path.is_file())
        .or_else(|| {
            gb_entry
                .and_then(|entry| entry.media_path.as_deref())
                .filter(|path| path.is_file())
        })
}

fn viewer(app: &mut App, ui: &mut egui::Ui, sender: &str) {
    let palette = app.palette;
    let locale = app.locale;
    let groups = groups_for_app(app);
    let Some(group_idx) = groups
        .iter()
        .position(|group| group.sender == sender && !group.statuses.is_empty())
    else {
        if !app.statuses_loaded {
            let mut close = false;
            Frame::new()
                .fill(STAGE_BG)
                .inner_margin(Margin::symmetric(14, 8))
                .show(ui, |ui| {
                    let room = super::pane::caption_header(ui, vec2(14.0, 8.0));
                    ui.horizontal(|ui| {
                        ui.set_min_height(super::conversation::HEADER_ROW);
                        ui.add_space(room.left);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.add_space(room.right);
                            close = theme::icon_button(
                                ui,
                                Icon::X,
                                18.0,
                                Color32::from_white_alpha(200),
                                Color32::WHITE,
                                gettext(locale, "Close").as_ref(),
                            )
                            .clicked();
                        });
                    });
                });
            body_with_fill(STAGE_BG, ui, |ui| {
                let area = ui.max_rect();
                let mut middle = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(area)
                        .layout(Layout::top_down(Align::Center)),
                );
                middle.add_space(((area.height() - 26.0) / 2.0).max(0.0));
                theme::spinner(&mut middle, 26.0, Color32::WHITE);
            });
            if close {
                app.actions.push(Action::CloseStatusViewer);
            }
            return;
        }
        app.actions.push(Action::CloseStatusViewer);
        return;
    };
    let prev_target: Option<(ChatId, usize)> = group_idx
        .checked_sub(1)
        .and_then(|idx| groups.get(idx))
        .map(|group| (group.sender.clone(), group.statuses.len().saturating_sub(1)));
    let next_sender = groups.get(group_idx + 1).map(|group| group.sender.clone());
    let group = groups[group_idx].clone();
    let index = app.status_index.min(group.statuses.len() - 1);
    let status = group.statuses[index].clone();
    let is_own = group.ours();
    if !status.viewed {
        app.actions.push(Action::MarkStatusViewed {
            id: status.id.clone(),
            sender: group.sender.clone(),
        });
    }
    let gb_entry = app
        .gb
        .statuses
        .iter()
        .find(|entry| entry.id == status.id)
        .cloned();
    let deleted_by_sender = gb_entry
        .as_ref()
        .is_some_and(|entry| entry.deleted_by_sender);
    let viewers: Vec<crate::gb::StatusViewer> = gb_entry
        .as_ref()
        .map(|entry| entry.viewers.clone())
        .unwrap_or_default();
    let media_path =
        status_media_path(&status, gb_entry.as_ref()).map(std::path::Path::to_path_buf);
    let downloadable = media_path.is_some();
    let cfg = app.settings.gb.worker_config();
    let anonymous =
        cfg.hide_status_view_for(&group.sender) || cfg.hide_second_tick_for(&group.sender);
    let watching = app
        .settings
        .gb
        .notify_status_contacts
        .iter()
        .any(|id| id == &group.sender);
    let is_video = matches!(status.content, Content::Video { .. });
    let video_playing = is_video.then(|| app.video.status(&status.id)).flatten();
    let paused = if is_video {
        if let Some(playing) = video_playing.as_ref() {
            playing.state == crate::video::State::Paused
        } else if app.video_status.as_deref() == Some(status.id.as_str()) {
            true
        } else {
            app.gb.status_story_paused
        }
    } else {
        app.gb.status_story_paused
    };
    let stamp = crate::util::chat_stamp(locale, status.timestamp);
    let title = group.title(locale);
    let header_events = viewer_header(
        app,
        ui,
        &ViewerHeaderState {
            group: &group,
            title: &title,
            stamp: &stamp,
            anonymous,
            deleted_by_sender,
            watching,
            downloadable,
            paused,
        },
    );
    let mut actions = Vec::new();
    let mut toggle_pause = header_events.toggle_pause;
    let mut video_auto_started = false;
    let mut step_prev = false;
    let mut step_next = false;
    let mut auto_advance = false;
    let mut select_index: Option<usize> = None;

    if header_events.close {
        actions.push(Action::CloseStatusViewer);
    }
    if header_events.download {
        actions.push(Action::GbSaveStatus(status.id.clone()));
    }
    if header_events.toggle_watch {
        actions.push(Action::GbToggleWatchStatus(group.sender.clone()));
    }

    let reply_id = egui::Id::unique("gb-status-reply-input");
    let reply_focused = ui.memory(|memory| memory.has_focus(reply_id));

    let media_loading = matches!(status.content, Content::Image { .. }) && media_path.is_none();
    let hold_story = app.gb.status_story_paused
        || reply_focused
        || !app.gb.status_reply_draft.is_empty()
        || (is_own && app.gb.status_viewers_open)
        || !app.status_viewer_seen()
        || media_loading;

    let story_progress = if is_video {
        video_playing
            .as_ref()
            .and_then(|st| {
                let total = st.total.as_secs_f32();
                (total > 0.05).then_some((st.position.as_secs_f32() / total).clamp(0.0, 1.0))
            })
            .unwrap_or(0.0)
    } else if hold_story {
        if let Some(started) = app.gb.status_story_started.take() {
            app.gb.status_story_elapsed += started.elapsed();
        }
        (app.gb.status_story_elapsed.as_secs_f32() / STORY_SECS).clamp(0.0, 1.0)
    } else {
        let started = *app
            .gb
            .status_story_started
            .get_or_insert_with(std::time::Instant::now);
        let elapsed = app.gb.status_story_elapsed + started.elapsed();
        let frac = (elapsed.as_secs_f32() / STORY_SECS).clamp(0.0, 1.0);
        if frac >= 1.0 {
            auto_advance = true;
        } else {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(50));
        }
        frac
    };

    body_with_fill(STAGE_BG, ui, |ui| {
        if let Some(seg) = progress(
            ui,
            &group.sender,
            group.statuses.len(),
            index,
            story_progress,
        ) {
            select_index = Some(seg);
        }
        ui.add_space(GAP);
        let (card, _) = ui.allocate_exact_size(ui.available_size(), Sense::hover());
        ui.ctx()
            .data_mut(|data| data.insert_temp(card_rect_id(), card));
        let bottom_h = if is_own { 52.0 } else { 92.0 };
        let media_card = Rect::from_min_max(
            card.min,
            pos2(
                card.right(),
                (card.bottom() - bottom_h).max(card.top() + 80.0),
            ),
        );
        post(
            app,
            ui,
            media_card,
            &status,
            media_path.as_deref(),
            &mut PostOut {
                actions: &mut actions,
                toggle_pause: &mut toggle_pause,
                video_auto_started: &mut video_auto_started,
            },
        );
        let arrow = |ui: &mut egui::Ui, center: egui::Pos2, icon: Icon, label: &str| {
            let rect = Rect::from_center_size(center, Vec2::splat(ARROW));
            ui.painter()
                .circle_filled(center, ARROW / 2.0, Color32::from_white_alpha(32));
            let mut child = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(rect)
                    .layout(Layout::centered_and_justified(egui::Direction::LeftToRight)),
            );
            theme::icon_button(
                &mut child,
                icon,
                18.0,
                Color32::WHITE,
                Color32::WHITE,
                label,
            )
            .clicked()
        };
        let inset = GAP + ARROW / 2.0;
        if (index > 0 || prev_target.is_some())
            && arrow(
                ui,
                pos2(media_card.left() + inset, media_card.center().y),
                Icon::ChevronLeft,
                gettext(locale, "Previous").as_ref(),
            )
        {
            step_prev = true;
        }
        if (index + 1 < group.statuses.len() || next_sender.is_some())
            && arrow(
                ui,
                pos2(media_card.right() - inset, media_card.center().y),
                Icon::ChevronRight,
                gettext(locale, "Next").as_ref(),
            )
        {
            step_next = true;
        }
        let bar_w = card.width().min(600.0);
        let bar_x = card.center().x - bar_w / 2.0;
        if is_own {
            let viewer_count = viewers.len();
            let pill_label =
                gettext(locale, "Viewed by {count}").replace("{count}", &viewer_count.to_string());
            let pill_area = Rect::from_min_max(
                pos2(bar_x, (card.bottom() - 44.0).max(media_card.bottom() + 4.0)),
                pos2(bar_x + bar_w, card.bottom()),
            );
            let mut pill_ui = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(pill_area)
                    .layout(Layout::centered_and_justified(egui::Direction::LeftToRight)),
            );
            let toggle_resp = Frame::new()
                .fill(Color32::from_white_alpha(28))
                .stroke(Stroke::new(1.0, Color32::from_white_alpha(48)))
                .corner_radius(CornerRadius::same(18))
                .inner_margin(Margin::symmetric(14, 7))
                .show(&mut pill_ui, |ui| {
                    ui.horizontal(|ui| {
                        theme::icon(ui, Icon::Eye, 15.0, Color32::WHITE);
                        ui.add_space(4.0);
                        theme::text(ui, &pill_label, theme::medium(13.0), Color32::WHITE);
                    });
                })
                .response
                .interact(Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            if toggle_resp.clicked() {
                app.gb.status_viewers_open = !app.gb.status_viewers_open;
            }
            if app.gb.status_viewers_open {
                let drawer_h = 260.0_f32.min((card.height() - 72.0).max(120.0));
                let drawer_bottom = pill_area.top() - 8.0;
                let drawer_rect = Rect::from_min_max(
                    pos2(bar_x, (drawer_bottom - drawer_h).max(card.top())),
                    pos2(bar_x + bar_w, drawer_bottom),
                );
                let layer = egui::LayerId::new(
                    egui::Order::Middle,
                    egui::Id::unique("gb-status-viewers-drawer"),
                );
                ui.scope_builder(
                    egui::UiBuilder::new()
                        .max_rect(drawer_rect)
                        .layer_id(layer)
                        .layout(Layout::top_down(Align::Min)),
                    |ui| {
                        ui.interact(
                            drawer_rect,
                            egui::Id::unique("gb-status-viewers-drawer-bg"),
                            Sense::click(),
                        );
                        Frame::new()
                            .fill(Color32::from_black_alpha(228))
                            .stroke(Stroke::new(1.0, Color32::from_white_alpha(42)))
                            .corner_radius(CornerRadius::same(12))
                            .inner_margin(Margin::same(14))
                            .show(ui, |ui| {
                                ui.set_min_size(vec2(
                                    (drawer_rect.width() - 28.0).max(160.0),
                                    (drawer_rect.height() - 28.0).max(80.0),
                                ));
                                ui.horizontal(|ui| {
                                    theme::text(
                                        ui,
                                        &pill_label,
                                        theme::semibold(13.5),
                                        Color32::WHITE,
                                    );
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if theme::icon_button(
                                            ui,
                                            Icon::X,
                                            15.0,
                                            Color32::from_white_alpha(190),
                                            Color32::WHITE,
                                            gettext(locale, "Close").as_ref(),
                                        )
                                        .clicked()
                                        {
                                            app.gb.status_viewers_open = false;
                                        }
                                    });
                                });
                                ui.add_space(6.0);
                                if viewers.is_empty() {
                                    theme::text(
                                        ui,
                                        gettext(locale, "No views yet"),
                                        theme::regular(13.0),
                                        Color32::from_white_alpha(160),
                                    );
                                } else {
                                    egui::ScrollArea::vertical()
                                        .id_salt(("gb-status-viewers-scroll", &status.id))
                                        .max_height((drawer_rect.height() - 68.0).max(60.0))
                                        .auto_shrink([false, false])
                                        .show(ui, |ui| {
                                            for viewer in &viewers {
                                                let v_name =
                                                    viewer.name.clone().unwrap_or_else(|| {
                                                        app.display_name(&viewer.id)
                                                    });
                                                let v_pic = app.avatar(&viewer.id);
                                                ui.horizontal(|ui| {
                                                    let (av_rect, _) = ui.allocate_exact_size(
                                                        Vec2::splat(28.0),
                                                        Sense::hover(),
                                                    );
                                                    widgets::paint_avatar(
                                                        ui,
                                                        &palette,
                                                        av_rect,
                                                        &v_name,
                                                        &viewer.id,
                                                        v_pic.as_deref(),
                                                    );
                                                    ui.add_space(4.0);
                                                    theme::text(
                                                        ui,
                                                        &v_name,
                                                        theme::medium(13.0),
                                                        Color32::WHITE,
                                                    );
                                                    ui.with_layout(
                                                        Layout::right_to_left(Align::Center),
                                                        |ui| {
                                                            theme::text(
                                                                ui,
                                                                crate::gb::format_local_short(
                                                                    viewer.viewed_at,
                                                                ),
                                                                theme::regular(11.5),
                                                                Color32::from_white_alpha(160),
                                                            );
                                                        },
                                                    );
                                                });
                                                ui.add_space(4.0);
                                            }
                                        });
                                }
                            });
                    },
                );
            }
        } else {
            let reply_area = Rect::from_min_max(
                pos2(bar_x, (card.bottom() - 84.0).max(media_card.bottom() + 4.0)),
                pos2(bar_x + bar_w, card.bottom()),
            );
            let mut reply_ui = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(reply_area)
                    .layout(Layout::top_down(Align::Min)),
            );
            reply_ui.horizontal(|ui| {
                let reactions = ["😂", "😮", "😍", "😢", "👏", "🔥"];
                let btn_size = 34.0;
                let gap = 8.0;
                ui.spacing_mut().item_spacing.x = gap;
                let row_w = reactions.len() as f32 * btn_size
                    + (reactions.len().saturating_sub(1)) as f32 * gap;
                let lead = ((bar_w - row_w) / 2.0 - gap).max(0.0);
                if lead > 0.0 {
                    ui.add_space(lead);
                }
                for emoji in reactions {
                    if ui
                        .add(
                            egui::Button::new(RichText::new(emoji).size(18.0))
                                .min_size(Vec2::splat(btn_size))
                                .fill(Color32::from_white_alpha(22))
                                .corner_radius(CornerRadius::same(17)),
                        )
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
                        actions.push(Action::GbReplyStatus {
                            sender: group.sender.clone(),
                            status_id: status.id.clone(),
                            text: emoji.to_owned(),
                        });
                    }
                }
            });
            reply_ui.add_space(8.0);
            let send_size = 38.0;
            let input_row_rect = reply_ui
                .allocate_exact_size(vec2(bar_w, send_size), Sense::hover())
                .0;
            let mut input_row = reply_ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(input_row_rect)
                    .layout(Layout::left_to_right(Align::Center)),
            );
            input_row.spacing_mut().item_spacing.x = 10.0;
            let pill_w = (bar_w - send_size - 10.0).max(120.0);
            let mut enter_pressed = false;
            Frame::new()
                .fill(Color32::from_white_alpha(26))
                .stroke(Stroke::new(1.0, Color32::from_white_alpha(40)))
                .corner_radius(CornerRadius::same(19))
                .inner_margin(Margin::symmetric(14, 8))
                .show(&mut input_row, |ui| {
                    ui.set_min_size(vec2((pill_w - 28.0).max(80.0), 20.0));
                    let resp = ui.add(
                        egui::TextEdit::singleline(&mut app.gb.status_reply_draft)
                            .id(reply_id)
                            .frame(Frame::NONE)
                            .hint_text(
                                RichText::new(gettext(locale, "Reply to status…"))
                                    .color(Color32::from_white_alpha(150)),
                            )
                            .desired_width((pill_w - 28.0).max(80.0))
                            .font(theme::regular(14.0))
                            .text_color(Color32::WHITE),
                    );
                    if resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                        enter_pressed = true;
                    }
                });
            let send_clicked = theme::circle_button(
                &mut input_row,
                Icon::Send,
                send_size,
                palette.accent,
                palette.accent_hover,
                palette.on_accent,
                gettext(locale, "Send").as_ref(),
            )
            .clicked();
            if (enter_pressed || send_clicked) && !app.gb.status_reply_draft.trim().is_empty() {
                let text = std::mem::take(&mut app.gb.status_reply_draft);
                actions.push(Action::GbReplyStatus {
                    sender: group.sender.clone(),
                    status_id: status.id.clone(),
                    text,
                });
            }
        }
    });

    if !reply_focused && !ui.ctx().egui_wants_keyboard_input() {
        if ui.input(|input| input.key_pressed(Key::ArrowRight)) {
            step_next = true;
        }
        if ui.input(|input| input.key_pressed(Key::ArrowLeft)) {
            step_prev = true;
        }
        if ui.input(|input| input.key_pressed(Key::Space)) {
            toggle_pause = true;
        }
    }

    if let Some(seg) = select_index {
        actions.push(Action::SelectStatus(seg));
    } else if toggle_pause {
        if is_video {
            app.gb.status_story_paused = !paused;
            if video_auto_started && app.gb.status_story_paused {
                actions.retain(|action| {
                    !matches!(action, Action::PlayVideo { message, .. } if message == &status.id)
                });
            } else if !video_auto_started && let Some(path) = media_path {
                actions.push(Action::PlayVideo {
                    message: status.id.clone(),
                    path,
                });
            }
        } else if !paused {
            if let Some(started) = app.gb.status_story_started.take() {
                app.gb.status_story_elapsed += started.elapsed();
            }
            app.gb.status_story_paused = true;
        } else {
            app.gb.status_story_paused = false;
            app.gb.status_story_started = Some(std::time::Instant::now());
        }
    } else if step_prev {
        if index > 0 {
            actions.push(Action::PreviousStatus);
        } else if let Some((prev, prev_last)) = prev_target {
            actions.push(Action::OpenStatusAt {
                sender: prev,
                index: prev_last,
            });
        }
    } else if step_next || auto_advance {
        if index + 1 < group.statuses.len() {
            actions.push(Action::NextStatus);
        } else if let Some(next) = next_sender {
            actions.push(Action::OpenStatusSender(next));
        } else if auto_advance {
            actions.push(Action::CloseStatusViewer);
        }
    }

    app.actions.extend(actions);
}

const ARROW: f32 = 36.0;

struct PostOut<'a> {
    actions: &'a mut Vec<Action>,
    toggle_pause: &'a mut bool,
    video_auto_started: &'a mut bool,
}

fn post(
    app: &App,
    ui: &mut egui::Ui,
    card: Rect,
    status: &StatusUpdate,
    media_path: Option<&std::path::Path>,
    out: &mut PostOut<'_>,
) {
    let locale = app.locale;
    let radius = egui::CornerRadius::same(CARD_RADIUS);
    let inner = card.shrink2(vec2(GAP * 2.0 + ARROW, PAD));
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(inner)
            .layout(Layout::top_down(Align::Center)),
    );
    let ui = &mut child;
    match &status.content {
        Content::Text { text, .. } => {
            ui.painter().rect_filled(
                card,
                radius,
                background_color(status.background.unwrap_or(BACKGROUNDS[0])),
            );
            let laid = widgets::paragraph(
                ui,
                text,
                theme::semibold(22.0),
                Color32::WHITE,
                inner.width(),
                Align::Center,
            );
            let height = laid.size().y;
            egui::ScrollArea::vertical()
                .id_salt(("status-text", &status.id))
                .max_height(inner.height())
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.vertical_centered(|ui| {
                        ui.add_space(((inner.height() - height) / 2.0).max(0.0));
                        laid.show(ui, Color32::WHITE);
                    });
                });
        }
        Content::Image { caption, media, .. } => {
            ui.painter().rect_filled(card, radius, STAGE_CARD_BG);
            let caption_height = caption
                .as_ref()
                .map_or(0.0, |caption| caption_height(ui, inner, caption));
            let room = vec2(inner.width(), (inner.height() - caption_height).max(0.0));
            let picture = match (media_path, media.width, media.height) {
                (Some(_), Some(width), Some(height)) if width > 0 && height > 0 => {
                    let size = vec2(width as f32, height as f32);
                    let scale = (room.x / size.x).min(room.y / size.y);
                    size * scale
                }
                _ => room,
            };
            let top = inner.top() + ((inner.height() - picture.y - caption_height) / 2.0).max(0.0);
            let picture_area =
                Rect::from_center_size(pos2(inner.center().x, top + picture.y / 2.0), picture);
            match media_path {
                Some(path) => {
                    ui.put(
                        picture_area,
                        widgets::file_image(ui, path).fit_to_exact_size(picture_area.size()),
                    );
                }
                None => missing(
                    ui,
                    picture_area,
                    MissingMedia {
                        failed: media.path.is_some() || status.download_failed,
                        downloading: gettext(locale, "Downloading the picture…"),
                        could_not: gettext(locale, "Could not download the picture"),
                        try_again: gettext(locale, "Try again"),
                    },
                    &status.id,
                    out.actions,
                ),
            }
            if let Some(caption) = caption {
                caption_below(ui, inner, picture_area, caption);
            }
        }
        Content::Video { caption, media, .. } => {
            ui.painter().rect_filled(card, radius, STAGE_CARD_BG);
            let caption_height = caption
                .as_ref()
                .map_or(0.0, |caption| caption_height(ui, inner, caption));
            let room = vec2(inner.width(), (inner.height() - caption_height).max(0.0));
            let playing = media_path.and_then(|_| app.video.status(&status.id));
            let shape = playing
                .as_ref()
                .and_then(|playing| playing.frame.as_ref())
                .map(|frame| frame.resolution_vec2())
                .or_else(|| match (media.width, media.height) {
                    (Some(width), Some(height)) if width > 0 && height > 0 => {
                        Some(vec2(width as f32, height as f32))
                    }
                    _ => None,
                })
                .filter(|shape| shape.x > 0.0 && shape.y > 0.0);
            let picture = shape.map_or(room, |shape| {
                shape * (room.x / shape.x).min(room.y / shape.y)
            });
            let top = inner.top() + ((inner.height() - picture.y - caption_height) / 2.0).max(0.0);
            let picture_area =
                Rect::from_center_size(pos2(inner.center().x, top + picture.y / 2.0), picture);
            match media_path {
                Some(path) => clip(
                    app,
                    ui,
                    ClipArgs {
                        area: ClipArea {
                            picture: picture_area,
                            controls: controls_area(picture_area, inner),
                        },
                        status,
                        path,
                        playing,
                    },
                    out,
                ),
                None => {
                    let failed = media.path.is_some() || status.download_failed;
                    if !failed {
                        out.actions.push(Action::FetchStatusVideo {
                            id: status.id.clone(),
                        });
                    }
                    missing(
                        ui,
                        picture_area,
                        MissingMedia {
                            failed,
                            downloading: gettext(locale, "Downloading the video…"),
                            could_not: gettext(locale, "Could not download the video"),
                            try_again: gettext(locale, "Try again"),
                        },
                        &status.id,
                        out.actions,
                    );
                }
            }
            if let Some(caption) = caption {
                caption_below(ui, inner, picture_area, caption);
            }
        }
        other => {
            ui.painter().rect_filled(card, radius, STAGE_CARD_BG);
            ui.add_space(((inner.height() - 20.0) / 2.0).max(0.0));
            theme::text(
                ui,
                other.summary_in(locale).as_str(),
                theme::regular(14.0),
                Color32::from_white_alpha(190),
            );
        }
    }
}

fn caption_text(ui: &egui::Ui, inner: Rect, caption: &str) -> widgets::Line {
    widgets::paragraph(
        ui,
        caption,
        theme::regular(14.0),
        Color32::WHITE,
        inner.width(),
        Align::Center,
    )
}

fn caption_height(ui: &egui::Ui, inner: Rect, caption: &str) -> f32 {
    GAP + caption_text(ui, inner, caption).size().y
}

fn caption_below(ui: &mut egui::Ui, inner: Rect, above: Rect, caption: &str) {
    let mut below = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(Rect::from_min_max(
                pos2(inner.left(), above.bottom() + GAP),
                inner.max,
            ))
            .layout(Layout::top_down(Align::Center)),
    );
    caption_text(&below, inner, caption).show(&mut below, Color32::WHITE);
}

struct MissingMedia<'a> {
    failed: bool,
    downloading: std::borrow::Cow<'a, str>,
    could_not: std::borrow::Cow<'a, str>,
    try_again: std::borrow::Cow<'a, str>,
}

fn missing(
    ui: &mut egui::Ui,
    area: Rect,
    texts: MissingMedia<'_>,
    id: &str,
    actions: &mut Vec<Action>,
) {
    let message = if texts.failed {
        texts.could_not
    } else {
        texts.downloading
    };
    let mut middle = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(area)
            .layout(Layout::top_down(Align::Center)),
    );
    let height = if texts.failed { 64.0 } else { 56.0 };
    middle.add_space(((area.height() - height) / 2.0).max(0.0));
    if !texts.failed {
        theme::spinner(&mut middle, 26.0, Color32::WHITE);
        middle.add_space(10.0);
    }
    theme::text(
        &mut middle,
        message.as_ref(),
        theme::regular(14.0),
        Color32::from_white_alpha(190),
    );
    if texts.failed {
        middle.add_space(8.0);
    }
    if texts.failed
        && theme::icon_button(
            &mut middle,
            Icon::Refresh,
            18.0,
            Color32::from_white_alpha(200),
            Color32::WHITE,
            texts.try_again.as_ref(),
        )
        .clicked()
    {
        actions.push(Action::RetryStatusMedia { id: id.to_owned() });
    }
}

/// The narrowest bar that holds the video's play button, time, seek track,
/// speed and sound without overlapping.
const CONTROLS_MIN_WIDTH: f32 = 240.0;

/// Where a status clip's controls go: along the clip's foot, but at least
/// [`CONTROLS_MIN_WIDTH`] wide (as far as the card allows), so a tall clip in
/// a short window keeps its seek track and buttons apart.
fn controls_area(picture: Rect, room: Rect) -> Rect {
    let width = picture
        .width()
        .max(CONTROLS_MIN_WIDTH)
        .min(room.width().max(picture.width()));
    let left = (picture.center().x - width / 2.0)
        .max(room.left())
        .min(room.right() - width);
    Rect::from_min_max(
        pos2(left, picture.top()),
        pos2(left + width, picture.bottom()),
    )
}

/// Where a status clip draws: the picture, and the bar under its controls.
struct ClipArea {
    picture: Rect,
    controls: Rect,
}

struct ClipArgs<'a> {
    area: ClipArea,
    status: &'a StatusUpdate,
    path: &'a std::path::Path,
    playing: Option<crate::video::Status>,
}

fn clip(app: &App, ui: &mut egui::Ui, args: ClipArgs<'_>, out: &mut PostOut<'_>) {
    let ClipArea {
        picture: area,
        controls,
    } = args.area;
    let status = args.status;
    let path = args.path;
    let playing = args.playing;
    let palette = app.palette;
    let play = || Action::PlayVideo {
        message: status.id.clone(),
        path: path.to_owned(),
    };
    if app.video_status.as_deref() != Some(status.id.as_str()) && !app.gb.status_story_paused {
        out.actions.push(play());
        *out.video_auto_started = true;
    }
    app.video.saw(&status.id);
    let frame = playing.as_ref().and_then(|playing| playing.frame.clone());
    match &frame {
        Some(frame) => {
            ui.painter().image(
                frame.id(),
                area,
                Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                Color32::WHITE,
            );
        }
        None => {
            ui.painter().rect_filled(area, 8.0, palette.shadow);
        }
    }
    let response = ui
        .interact(
            area,
            ui.scope_id().with(("status-video", &status.id)),
            Sense::click(),
        )
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let label = gettext(app.locale, "Play or pause the video");
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), label.as_ref())
    });
    theme::reveal_focus(&response);
    if response.clicked() {
        *out.toggle_pause = true;
    }
    let disc = Rect::from_center_size(area.center(), Vec2::splat(64.0));
    match playing {
        Some(playing) => {
            if frame.is_none() {
                theme::paint_spinner(ui, disc, 28.0, Color32::WHITE);
            }
            crate::ui::conversation::video_controls(
                ui,
                &crate::ui::conversation::VideoControls {
                    player: &app.video,
                    locale: app.locale,
                    accent: palette.accent,
                    expanded: false,
                    window: false,
                },
                &status.id,
                path,
                controls,
                &playing,
                out.actions,
            );
        }
        None => {
            ui.painter()
                .circle_filled(disc.center(), 32.0, palette.shadow);
            theme::paint_icon(ui, Icon::Play, disc, 28.0, Color32::WHITE);
        }
    }
}

fn progress(
    ui: &mut egui::Ui,
    sender: &str,
    count: usize,
    index: usize,
    current_fill: f32,
) -> Option<usize> {
    let count = count.max(1);
    let spacing = 5.0;
    let (strip, _) = ui.allocate_exact_size(vec2(ui.available_width(), 3.5), Sense::hover());
    let width = (strip.width() - spacing * (count - 1) as f32) / count as f32;
    let mut clicked = None;
    for position in 0..count {
        let left = strip.left() + position as f32 * (width + spacing);
        let bar = Rect::from_min_size(pos2(left, strip.top()), vec2(width, strip.height()));
        ui.painter()
            .rect_filled(bar, 2.0, Color32::from_white_alpha(65));
        let fill = if position < index {
            1.0
        } else if position == index {
            current_fill.clamp(0.0, 1.0)
        } else {
            0.0
        };
        if fill > 0.0 {
            let filled = Rect::from_min_size(bar.min, vec2(width * fill, bar.height()));
            ui.painter().rect_filled(filled, 2.0, Color32::WHITE);
        }
        let hit = ui
            .interact(
                bar.expand2(vec2(0.0, 6.0)),
                ui.scope_id().with(("status-seg", sender, position)),
                Sense::click(),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        if hit.clicked() {
            clicked = Some(position);
        }
    }
    clicked
}

fn composer_gb_options(
    app: &mut App,
    ui: &mut egui::Ui,
    locale: Locale,
    palette: &Palette,
    busy: bool,
    actions: &mut Vec<Action>,
) {
    let gb_busy = app.gb.status_publish_busy;
    let disabled = busy || gb_busy;
    Frame::new()
        .fill(palette.surface)
        .stroke(Stroke::new(1.0, palette.outline))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(8))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 4.0);
                ui.add_enabled(
                    !disabled,
                    egui::Checkbox::new(
                        &mut app.gb.status_publish_hd,
                        gettext(locale, "HD quality").as_ref(),
                    ),
                );
                for secs in [30u32, 60u32] {
                    let selected = if secs == 60 {
                        app.gb.status_publish_seg_secs >= 60
                    } else {
                        app.gb.status_publish_seg_secs < 60
                    };
                    ui.add_enabled_ui(!disabled, |ui| {
                        if theme::soft_button(ui, palette, None, &format!("{secs}s"), selected)
                            .clicked()
                        {
                            app.gb.status_publish_seg_secs = secs;
                        }
                    });
                }
                ui.add_enabled_ui(!disabled, |ui| {
                    if theme::soft_button(
                        ui,
                        palette,
                        Some(Icon::Image),
                        &gettext(locale, "Post photo / long video…"),
                        false,
                    )
                    .clicked()
                    {
                        actions.push(Action::GbPickStatusMedia {
                            hd: app.gb.status_publish_hd,
                            segment_secs: app.gb.status_publish_seg_secs,
                            caption: app.status_caption.clone(),
                        });
                    }
                });
            });
            ui.add_space(6.0);
            super::gb::status_audience_controls(app, ui, locale, palette, disabled);
            if gb_busy || app.gb.status_publish_progress.is_some() {
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    theme::spinner(ui, 13.0, palette.accent);
                    let progress_text = if let Some((part, total)) = app.gb.status_publish_progress
                    {
                        gettext(locale, "Publishing part {part} of {total}…")
                            .replace("{part}", &part.to_string())
                            .replace("{total}", &total.to_string())
                    } else {
                        gettext(locale, "Publishing status…").into_owned()
                    };
                    theme::text(ui, progress_text, theme::medium(11.5), palette.accent);
                    ui.add_space(6.0);
                    if theme::soft_button(ui, palette, None, &gettext(locale, "Cancel"), false)
                        .clicked()
                    {
                        actions.push(Action::GbCancelStatusPublish);
                    }
                });
            }
        });
}

fn composer(app: &mut App, ui: &mut egui::Ui) {
    let palette = app.palette;
    let locale = app.locale;
    if header(app, ui, None, gettext(locale, "New status").as_ref(), None) {
        app.actions.push(Action::ComposeStatus);
    }
    let posting = app.status_posting.is_some() || app.gb.status_publish_busy;
    let mut actions = Vec::new();
    body(&palette, ui, |ui| {
        let audience_picker = matches!(
            app.gb.status_audience_mode,
            StatusAudienceMode::Exclude | StatusAudienceMode::OnlyShareWith
        );
        let progress_row = app.gb.status_publish_busy || app.gb.status_publish_progress.is_some();
        let options_reserve =
            if audience_picker { 248.0 } else { 108.0 } + if progress_row { 32.0 } else { 0.0 };
        let max_card = (ui.available_height() - GAP - CONTROLS).max(0.0);
        let card_height = (ui.available_height() - GAP - CONTROLS - 8.0 - options_reserve)
            .clamp(120.0_f32.min(max_card), max_card);
        let (card, _) =
            ui.allocate_exact_size(vec2(ui.available_width(), card_height), Sense::hover());
        ui.ctx()
            .data_mut(|data| data.insert_temp(card_rect_id(), card));
        ui.add_space(GAP);
        let radius = egui::CornerRadius::same(CARD_RADIUS);
        if let Some(path) = app.status_image.clone() {
            ui.painter().rect_filled(card, radius, palette.surface);
            let area = card.shrink(PAD);
            ui.put(area, widgets::file_image(ui, &path).max_size(area.size()));
            ui.allocate_ui_with_layout(
                vec2(ui.available_width(), CONTROLS),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.spacing_mut().item_spacing.x = GAP;
                    if theme::icon_button(
                        ui,
                        Icon::Trash,
                        18.0,
                        palette.secondary,
                        palette.text,
                        gettext(locale, "Remove the picture").as_ref(),
                    )
                    .clicked()
                    {
                        app.status_image = None;
                        app.status_caption.clear();
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = GAP;
                        let post = ui.add_enabled_ui(!posting, |ui| {
                            theme::icon_button(
                                ui,
                                Icon::Send,
                                18.0,
                                palette.accent,
                                palette.accent,
                                gettext(locale, "Post").as_ref(),
                            )
                        });
                        if post.inner.clicked() {
                            let caption = (!app.status_caption.trim().is_empty())
                                .then(|| app.status_caption.trim().to_owned());
                            actions.push(Action::PostStatusImage {
                                path: path.clone(),
                                caption,
                            });
                        }
                        ui.add(
                            egui::TextEdit::singleline(&mut app.status_caption)
                                .hint_text(gettext(locale, "Caption").as_ref())
                                .desired_width(ui.available_width()),
                        );
                    });
                },
            );
        } else {
            ui.painter()
                .rect_filled(card, radius, background_color(app.status_background));
            let mut field = ui.new_child(egui::UiBuilder::new().max_rect(card.shrink(PAD)));
            field.add(
                egui::TextEdit::multiline(&mut app.status_text)
                    .hint_text(
                        RichText::new(gettext(locale, "Type a status").as_ref())
                            .color(Color32::from_white_alpha(160)),
                    )
                    .text_color(Color32::WHITE)
                    .font(theme::semibold(18.0))
                    .align(egui::Align2::CENTER_TOP)
                    .min_size(card.shrink(PAD).size())
                    .desired_width(f32::INFINITY)
                    .frame(egui::Frame::NONE),
            );
            ui.allocate_ui_with_layout(
                vec2(ui.available_width(), CONTROLS),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    for background in BACKGROUNDS {
                        swatch(app, ui, background);
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = GAP;
                        let ready = !posting && !app.status_text.trim().is_empty();
                        let post = ui.add_enabled_ui(ready, |ui| {
                            theme::icon_button(
                                ui,
                                Icon::Send,
                                18.0,
                                palette.accent,
                                palette.accent,
                                gettext(locale, "Post").as_ref(),
                            )
                        });
                        if post.inner.clicked() {
                            let text = app.status_text.trim().to_owned();
                            if app.gb.status_audience_mode == StatusAudienceMode::Default {
                                actions.push(Action::PostStatusText {
                                    text,
                                    background: app.status_background,
                                });
                            } else {
                                actions.push(Action::GbPublishStatusText {
                                    text,
                                    background: Some(app.status_background),
                                });
                            }
                        }
                        if theme::icon_button(
                            ui,
                            Icon::Image,
                            18.0,
                            palette.secondary,
                            palette.text,
                            gettext(locale, "Add a picture").as_ref(),
                        )
                        .clicked()
                        {
                            actions.push(Action::PickStatusImage);
                        }
                    });
                },
            );
        }
        ui.add_space(8.0);
        let options_h = ui.available_height().max(0.0);
        egui::ScrollArea::vertical()
            .id_salt("status-composer-options")
            .max_height(options_h)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                composer_gb_options(app, ui, locale, &palette, posting, &mut actions);
            });
    });
    app.actions.extend(actions);
}

/// One background to pick for a text status.
fn swatch(app: &mut App, ui: &mut egui::Ui, background: u32) {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(30.0), Sense::click());
    let selected = app.status_background == background;
    let name = background_name(app.locale, background);
    response.widget_info(|| {
        egui::WidgetInfo::selected(
            egui::Role::RadioButton,
            ui.is_enabled(),
            selected,
            name.as_ref(),
        )
    });
    let response = response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(name.as_ref());
    ui.painter()
        .circle_filled(rect.center(), 11.0, background_color(background));
    if selected {
        ui.painter()
            .circle_stroke(rect.center(), 14.0, (2.0, app.palette.accent));
    }
    if response.clicked() {
        app.status_background = background;
    }
}

#[cfg(test)]
mod tests {
    /// A tall clip in a short window keeps controls wide enough to use,
    /// centred on it and inside the card; a wide clip keeps its own width.
    #[test]
    fn a_tall_clip_keeps_room_for_its_controls() {
        use super::{CONTROLS_MIN_WIDTH, controls_area};
        use egui::{Rect, pos2, vec2};
        let room = Rect::from_min_size(pos2(10.0, 0.0), vec2(360.0, 240.0));
        // 9:16 at 240 points tall is 135 wide.
        let picture = Rect::from_center_size(room.center(), vec2(135.0, 240.0));
        let controls = controls_area(picture, room);
        assert_eq!(controls.width(), CONTROLS_MIN_WIDTH);
        assert_eq!(controls.center().x, picture.center().x);
        assert_eq!(controls.bottom(), picture.bottom());
        assert!(room.contains_rect(controls));
        // A card narrower than the minimum gives the controls all of it.
        let narrow = Rect::from_min_size(pos2(0.0, 0.0), vec2(180.0, 240.0));
        let picture = Rect::from_center_size(narrow.center(), vec2(60.0, 240.0));
        assert_eq!(controls_area(picture, narrow), narrow);
        // A wide clip's controls are its own width.
        let picture = Rect::from_center_size(room.center(), vec2(320.0, 180.0));
        assert_eq!(controls_area(picture, room), picture);
    }

    use super::*;

    fn status(id: &str, sender: &str, timestamp: i64, viewed: bool) -> StatusUpdate {
        StatusUpdate {
            id: id.into(),
            sender: sender.into(),
            sender_name: None,
            timestamp,
            from_me: sender == "me@s.whatsapp.net",
            content: Content::text(format!("post {id}")),
            background: None,
            viewed,
            download_failed: false,
        }
    }

    #[test]
    fn groups_put_ours_first_and_play_oldest_first() {
        let now = crate::util::now();
        let statuses = vec![
            status("a-new", "ada@s.whatsapp.net", now - 100, false),
            status("mine", "me@s.whatsapp.net", now - 300, true),
            status("a-old", "ada@s.whatsapp.net", now - 200, true),
            status("b", "bob@s.whatsapp.net", now - 50, false),
        ];
        let groups = grouped(&statuses);
        assert_eq!(
            groups
                .iter()
                .map(|group| group.sender.as_str())
                .collect::<Vec<_>>(),
            [
                "me@s.whatsapp.net",
                "bob@s.whatsapp.net",
                "ada@s.whatsapp.net"
            ]
        );
        let ada = groups.last().unwrap();
        assert_eq!(
            ada.statuses
                .iter()
                .map(|status| status.id.as_str())
                .collect::<Vec<_>>(),
            ["a-old", "a-new"]
        );
        assert_eq!(ada.unseen(), 1);
        assert_eq!(ada.latest(), now - 100);
    }

    #[test]
    fn updates_prefer_current_saved_names_without_changing_the_posts() {
        use crate::model::Contact;

        let directory = tempfile::tempdir().unwrap();
        let (mut app, _commands) = App::headless(
            crate::paths::AppDirs::under(directory.path()),
            crate::settings::Settings::default(),
        );
        let now = crate::util::now();
        let saved = "12025550101@s.whatsapp.net";
        let unsaved = "12025550102@s.whatsapp.net";
        let unnamed = "12025550103@s.whatsapp.net";
        let own = "me@s.whatsapp.net";
        let post = |sender, name: Option<&str>| {
            let mut post = status(sender, sender, now, false);
            post.sender_name = name.map(str::to_owned);
            post
        };
        app.statuses = vec![
            post(saved, Some("Profile name")),
            post(unsaved, Some("Visitor")),
            post(unnamed, None),
            post(own, Some("My profile")),
        ];
        let contact = |id: &str, name: Option<&str>| Contact {
            id: id.into(),
            full_name: name.map(str::to_owned),
            push_name: Some("Profile name".into()),
            saved: name.is_some(),
            ..Contact::default()
        };
        for entry in [
            contact(saved, Some("Saved name")),
            contact(unsaved, None),
            contact(unnamed, Some("   ")),
            contact(own, Some("Own address-book name")),
        ] {
            app.contacts.insert(entry.id.clone(), entry);
        }

        let title = |app: &App, sender| {
            groups_for_app(app)
                .into_iter()
                .find(|group| group.sender == sender)
                .unwrap()
                .title(Locale::English)
        };
        assert_eq!(title(&app, saved), "Saved name");
        assert_eq!(title(&app, unsaved), "Visitor");
        assert_eq!(title(&app, unnamed), "12025550103");
        assert_eq!(title(&app, own), "My status");

        app.contacts
            .insert(saved.into(), contact(saved, Some("New name")));
        assert_eq!(title(&app, saved), "New name");
        assert_eq!(app.statuses[0].sender_name.as_deref(), Some("Profile name"));
    }

    #[test]
    fn groups_drop_posts_past_their_24_hours() {
        let now = crate::util::now();
        let statuses = vec![
            status("fresh", "ada@s.whatsapp.net", now - 60, false),
            status(
                "expired",
                "bob@s.whatsapp.net",
                now - STATUS_LIFE_SECS - 1,
                false,
            ),
        ];
        let groups = grouped(&statuses);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].statuses[0].id, "fresh");
    }

    fn collect_texts(shape: &egui::Shape, out: &mut Vec<(String, Rect)>) {
        match shape {
            egui::Shape::Text(text) => out.push((
                text.galley.text().to_owned(),
                text.galley.rect.translate(text.pos.to_vec2()),
            )),
            egui::Shape::Vec(shapes) => shapes.iter().for_each(|s| collect_texts(s, out)),
            _ => {}
        }
    }

    fn render_viewer(
        app: &mut App,
        ctx: &egui::Context,
        events: Vec<egui::Event>,
    ) -> Vec<(String, Rect)> {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(1000.0, 700.0))),
                events,
                ..Default::default()
            },
            |ui| show(app, ui),
        );
        output.textures_delta.clear();
        let mut texts = Vec::new();
        for clipped in &output.shapes {
            collect_texts(&clipped.shape, &mut texts);
        }
        texts
    }

    #[test]
    fn anonymous_badge_reflects_global_and_per_contact_privacy() {
        let directory = tempfile::tempdir().unwrap();
        let (mut app, _commands) = App::headless(
            crate::paths::AppDirs::under(directory.path()),
            crate::settings::Settings::default(),
        );
        let ctx = egui::Context::default();
        app.attach(&ctx);
        let now = crate::util::now();
        app.page = crate::model::Page::Updates;
        app.statuses = vec![
            status("st-1", "1@s.whatsapp.net", now - 30, true),
            status("st-2", "2@s.whatsapp.net", now - 20, true),
        ];
        app.status_viewer = Some("1@s.whatsapp.net".into());
        app.settings.gb.anonymous_status_view = false;
        app.settings.gb.ghost_mode = false;
        app.settings.gb.hide_second_tick = false;

        let drawn = render_viewer(&mut app, &ctx, Vec::new());
        assert!(!drawn.iter().any(|(text, _)| text == "Anonymous"));

        app.settings.gb.anonymous_status_view = true;
        let drawn = render_viewer(&mut app, &ctx, Vec::new());
        assert!(drawn.iter().any(|(text, _)| text == "Anonymous"));

        app.settings.gb.anonymous_status_view = false;
        app.settings.gb.ghost_mode = true;
        let drawn = render_viewer(&mut app, &ctx, Vec::new());
        assert!(drawn.iter().any(|(text, _)| text == "Anonymous"));

        app.settings.gb.ghost_mode = false;
        app.settings.gb.chat_privacy.insert(
            "1@s.whatsapp.net".into(),
            crate::gb::ChatPrivacyOverride {
                hide_status_view: true,
                ..Default::default()
            },
        );
        let drawn = render_viewer(&mut app, &ctx, Vec::new());
        assert!(drawn.iter().any(|(text, _)| text == "Anonymous"));

        app.status_viewer = Some("2@s.whatsapp.net".into());
        let drawn = render_viewer(&mut app, &ctx, Vec::new());
        assert!(!drawn.iter().any(|(text, _)| text == "Anonymous"));
    }

    #[test]
    fn viewer_renders_reply_and_reactions_for_contact_and_viewers_for_own() {
        let directory = tempfile::tempdir().unwrap();
        let (mut app, _commands) = App::headless(
            crate::paths::AppDirs::under(directory.path()),
            crate::settings::Settings::default(),
        );
        let ctx = egui::Context::default();
        app.attach(&ctx);
        let now = crate::util::now();
        app.page = crate::model::Page::Updates;
        app.statuses = vec![
            status("st-peer", "1@s.whatsapp.net", now - 30, true),
            status("st-mine", "me@s.whatsapp.net", now - 20, true),
        ];
        app.gb.upsert_status(crate::gb::StatusEntry {
            id: "st-mine".into(),
            sender: "me@s.whatsapp.net".into(),
            sender_name: None,
            timestamp: now - 20,
            kind: crate::gb::StatusKind::Text,
            text: Some("post st-mine".into()),
            media_path: None,
            mime: None,
            deleted_by_sender: false,
            viewed: true,
            viewers: vec![
                crate::gb::StatusViewer {
                    id: "1@s.whatsapp.net".into(),
                    name: Some("Ada".into()),
                    viewed_at: now - 10,
                },
                crate::gb::StatusViewer {
                    id: "2@s.whatsapp.net".into(),
                    name: Some("Bob".into()),
                    viewed_at: now - 5,
                },
            ],
        });

        app.status_viewer = Some("1@s.whatsapp.net".into());
        let drawn = render_viewer(&mut app, &ctx, Vec::new());
        assert!(drawn.iter().any(|(text, _)| text == "Reply to status…"));
        assert!(!drawn.iter().any(|(text, _)| text.starts_with("Viewed by")));
        let fire_pos = drawn
            .iter()
            .find(|(text, _)| text == "🔥")
            .map(|(_, rect)| rect.center())
            .expect("reaction button painted");
        app.actions.clear();
        for pressed in [true, false] {
            render_viewer(
                &mut app,
                &ctx,
                vec![
                    egui::Event::PointerMoved(fire_pos),
                    egui::Event::PointerButton {
                        pos: fire_pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
            );
        }
        assert!(app.actions.iter().any(|action| matches!(
            action,
            Action::GbReplyStatus { sender, status_id, text }
                if sender == "1@s.whatsapp.net" && status_id == "st-peer" && text == "🔥"
        )));

        app.status_viewer = Some("me@s.whatsapp.net".into());
        app.gb.status_viewers_open = false;
        let drawn = render_viewer(&mut app, &ctx, Vec::new());
        assert!(drawn.iter().any(|(text, _)| text == "Viewed by 2"));
        assert!(!drawn.iter().any(|(text, _)| text == "Reply to status…"));
        assert!(!drawn.iter().any(|(text, _)| text == "Ada"));

        app.gb.status_viewers_open = true;
        let drawn = render_viewer(&mut app, &ctx, Vec::new());
        assert!(drawn.iter().any(|(text, _)| text == "Ada"));
        assert!(drawn.iter().any(|(text, _)| text == "Bob"));
    }

    #[test]
    fn stepping_back_from_first_status_opens_previous_senders_last_status() {
        let directory = tempfile::tempdir().unwrap();
        let (mut app, _commands) = App::headless(
            crate::paths::AppDirs::under(directory.path()),
            crate::settings::Settings::default(),
        );
        let ctx = egui::Context::default();
        app.attach(&ctx);
        let now = crate::util::now();
        app.page = crate::model::Page::Updates;
        app.statuses_loaded = true;
        app.window_focused = true;
        app.statuses = vec![
            status("a-1", "1@s.whatsapp.net", now - 30, true),
            status("a-2", "1@s.whatsapp.net", now - 20, true),
            status("a-3", "1@s.whatsapp.net", now - 10, true),
            status("b-1", "2@s.whatsapp.net", now - 50, true),
        ];
        app.status_viewer = Some("2@s.whatsapp.net".into());
        app.status_index = 0;

        render_viewer(&mut app, &ctx, Vec::new());
        app.actions.clear();
        render_viewer(
            &mut app,
            &ctx,
            vec![egui::Event::Key {
                key: Key::ArrowLeft,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        assert!(app.actions.iter().any(|action| matches!(
            action,
            Action::OpenStatusAt { sender, index }
                if sender == "1@s.whatsapp.net" && *index == 2
        )));
    }

    #[test]
    fn clicking_progress_segment_emits_select_status_without_direct_mutation() {
        let directory = tempfile::tempdir().unwrap();
        let (mut app, _commands) = App::headless(
            crate::paths::AppDirs::under(directory.path()),
            crate::settings::Settings::default(),
        );
        let ctx = egui::Context::default();
        app.attach(&ctx);
        let now = crate::util::now();
        app.page = crate::model::Page::Updates;
        app.statuses_loaded = true;
        app.window_focused = true;
        app.statuses = vec![
            status("a-1", "1@s.whatsapp.net", now - 30, true),
            status("a-2", "1@s.whatsapp.net", now - 20, true),
            status("a-3", "1@s.whatsapp.net", now - 10, true),
        ];
        app.status_viewer = Some("1@s.whatsapp.net".into());
        app.status_index = 0;

        render_viewer(&mut app, &ctx, Vec::new());
        let card = ctx
            .data(|data| data.get_temp::<Rect>(card_rect_id()))
            .expect("card rect recorded");
        let seg_y = card.top() - GAP - 1.75;
        let seg_w = (card.width() - 10.0) / 3.0;
        let seg_pos = pos2(card.left() + 2.0 * (seg_w + 5.0) + seg_w / 2.0, seg_y);

        app.actions.clear();
        for pressed in [true, false] {
            render_viewer(
                &mut app,
                &ctx,
                vec![
                    egui::Event::PointerMoved(seg_pos),
                    egui::Event::PointerButton {
                        pos: seg_pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
            );
        }
        assert!(
            app.actions
                .iter()
                .any(|action| matches!(action, Action::SelectStatus(2)))
        );
        assert_eq!(app.status_index, 0);
    }

    #[test]
    fn non_video_story_timer_freezes_on_hold_conditions() {
        let directory = tempfile::tempdir().unwrap();
        let (mut app, _commands) = App::headless(
            crate::paths::AppDirs::under(directory.path()),
            crate::settings::Settings::default(),
        );
        let ctx = egui::Context::default();
        app.attach(&ctx);
        let now = crate::util::now();
        app.page = crate::model::Page::Updates;
        app.statuses_loaded = true;
        app.window_focused = true;
        let image_loading = StatusUpdate {
            id: "st-img".into(),
            sender: "3@s.whatsapp.net".into(),
            sender_name: None,
            timestamp: now - 40,
            from_me: false,
            content: Content::Image {
                caption: None,
                media: crate::model::Media {
                    mime: "image/jpeg".into(),
                    size: 1024,
                    width: None,
                    height: None,
                    album: None,
                    path: None,
                    view_once: false,
                    state: crate::model::MediaState::Idle,
                },
                motion: None,
            },
            background: None,
            viewed: true,
            download_failed: false,
        };
        app.statuses = vec![
            status("st-peer", "1@s.whatsapp.net", now - 30, true),
            status("st-mine", "me@s.whatsapp.net", now - 20, true),
            image_loading,
        ];

        let past_limit = std::time::Duration::from_secs(10);
        let did_advance = |actions: &[Action]| {
            actions.iter().any(|action| {
                matches!(
                    action,
                    Action::NextStatus | Action::OpenStatusSender(_) | Action::CloseStatusViewer
                )
            })
        };

        app.status_viewer = Some("1@s.whatsapp.net".into());
        app.gb.status_story_started = None;
        app.gb.status_story_elapsed = past_limit;
        app.gb.status_story_paused = true;
        app.actions.clear();
        render_viewer(&mut app, &ctx, Vec::new());
        assert!(!did_advance(&app.actions));
        assert_eq!(app.gb.status_story_elapsed, past_limit);
        assert!(app.gb.status_story_started.is_none());

        app.gb.status_story_paused = false;
        app.gb.status_reply_draft = "hello".into();
        app.actions.clear();
        render_viewer(&mut app, &ctx, Vec::new());
        assert!(!did_advance(&app.actions));
        assert_eq!(app.gb.status_story_elapsed, past_limit);
        assert!(app.gb.status_story_started.is_none());

        app.gb.status_reply_draft.clear();
        app.status_viewer = Some("me@s.whatsapp.net".into());
        app.gb.status_viewers_open = true;
        app.actions.clear();
        render_viewer(&mut app, &ctx, Vec::new());
        assert!(!did_advance(&app.actions));
        assert_eq!(app.gb.status_story_elapsed, past_limit);
        assert!(app.gb.status_story_started.is_none());

        app.gb.status_viewers_open = false;
        app.status_viewer = Some("1@s.whatsapp.net".into());
        app.window_focused = false;
        app.actions.clear();
        render_viewer(&mut app, &ctx, Vec::new());
        assert!(!did_advance(&app.actions));
        assert_eq!(app.gb.status_story_elapsed, past_limit);
        assert!(app.gb.status_story_started.is_none());

        app.window_focused = true;
        app.status_viewer = Some("3@s.whatsapp.net".into());
        app.actions.clear();
        render_viewer(&mut app, &ctx, Vec::new());
        assert!(!did_advance(&app.actions));
        assert_eq!(app.gb.status_story_elapsed, past_limit);
        assert!(app.gb.status_story_started.is_none());

        app.status_viewer = Some("1@s.whatsapp.net".into());
        app.actions.clear();
        render_viewer(&mut app, &ctx, Vec::new());
        assert!(did_advance(&app.actions));
    }

    #[test]
    fn removing_composer_picture_clears_caption() {
        let directory = tempfile::tempdir().unwrap();
        let (mut app, _commands) = App::headless(
            crate::paths::AppDirs::under(directory.path()),
            crate::settings::Settings::default(),
        );
        let ctx = egui::Context::default();
        app.attach(&ctx);
        app.page = crate::model::Page::Updates;
        app.status_composing = true;
        app.status_image = Some(directory.path().join("photo.png"));
        app.status_caption = "Sunset".into();

        render_viewer(&mut app, &ctx, Vec::new());
        let remove_id = crate::ui::focus::named_button(&ctx, "Remove the picture")
            .expect("remove picture button named");
        let remove_pos = ctx
            .read_response(remove_id)
            .expect("remove picture response")
            .rect
            .center();

        for pressed in [true, false] {
            render_viewer(
                &mut app,
                &ctx,
                vec![
                    egui::Event::PointerMoved(remove_pos),
                    egui::Event::PointerButton {
                        pos: remove_pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
            );
        }
        assert!(app.status_image.is_none());
        assert!(app.status_caption.is_empty());
    }
}
