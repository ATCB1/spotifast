//! The playing song in the right panel: its cover large at the top, then its
//! words as they are sung, then the artist. The cover in the player bar
//! opens it.

use egui::{Align, Color32, CornerRadius, Frame, Margin, Rect, Sense, Vec2, pos2, vec2};

use crate::api::models::pick_image;
use crate::app::{App, NowPlaying};
use crate::i18n::{gettext, pgettext};
use crate::model::{Action, Loadable, Page};
use crate::theme::{self, Icon};

use super::widgets;

/// The space between the panel's cards, and inside each.
const GAP: f32 = 16.0;
const CARD_PADDING: i8 = 16;
const CARD_RADIUS: f32 = 10.0;
/// How much of the cover's colour the lyrics card takes.
const CARD_TINT: f32 = 0.55;
/// The lyrics card's words: their size, the space between lines, and how
/// tall a window it opens on them.
const LINE_SIZE: f32 = 20.0;
const LINE_GAP: f32 = 10.0;
const WORDS_HEIGHT: f32 = 236.0;
/// The words fade into the card over this much at its top and bottom.
const WORDS_FADE: f32 = 22.0;
/// How long the words take to move to the next line, in seconds.
const LINE_MOVE_SECONDS: f32 = 0.3;
/// The artist's picture, its height as a share of its width.
const ARTIST_PICTURE: f32 = 0.72;
/// The lines of a biography shown until the listener asks for the rest.
const BIOGRAPHY_ROWS: usize = 4;

pub fn side_panel(app: &mut App, ui: &mut egui::Ui) {
    let palette = app.palette;
    let locale = app.locale;
    let fit = super::yielding_panel(
        ui,
        "now-playing-panel",
        theme::SIDE_PANEL_MIN_WIDTH..=560.0,
        app.settings.queue_width,
        ui.available_width() - super::topbar::least_width(ui.ctx()),
    );
    let panel = egui::Panel::right("now-playing-panel")
        .resizable(true)
        .default_size(app.settings.queue_width)
        .size_range(fit.range.clone())
        .show_separator_line(false)
        .frame(
            Frame::new()
                .fill(palette.panel)
                .inner_margin(Margin::symmetric(12, 12)),
        );
    let response = panel.show(ui, |ui| {
        // The panel sits where the Queue would, under the same controls.
        let window_controls =
            super::window_controls_reservation(ui.ctx(), true, false, ui.available_width());
        ui.add_space(window_controls.queue_top);
        let mut close = false;
        egui::Sides::new().shrink_left().show(
            ui,
            |ui| {
                ui.add_space(4.0);
                theme::text(
                    ui,
                    gettext(locale, "Now playing"),
                    theme::bold(16.0),
                    palette.text,
                );
            },
            |ui| {
                close = theme::icon_button(
                    ui,
                    Icon::X,
                    18.0,
                    palette.secondary,
                    palette.text,
                    &gettext(locale, "Close"),
                )
                .clicked();
            },
        );
        if close {
            app.actions.push(Action::ToggleNowPlayingPanel);
        }
        ui.add_space(12.0);
        egui::ScrollArea::vertical()
            .id_salt("now-playing-panel-scroll")
            .auto_shrink([false, false])
            // Keep the cards clear of the scroll bar.
            .content_margin(Margin {
                left: 0,
                right: 12,
                top: 0,
                bottom: 12,
            })
            .show(ui, |ui| contents(app, ui));
    });
    // Shares the Queue panel's width, as Listening activity does, so
    // switching between them never moves the page.
    let width = response.response.rect.width();
    if (width - app.settings.queue_width).abs() > 1.0
        && super::panel_width_chosen(ui, "now-playing-panel", &fit)
    {
        app.settings.queue_width = width;
        app.actions.push(Action::SettingsChanged);
    }
}

fn contents(app: &mut App, ui: &mut egui::Ui) {
    let palette = app.palette;
    let Some(now) = app.now_playing() else {
        widgets::empty_state(
            ui,
            &palette,
            Icon::Music,
            &gettext(app.locale, "Nothing playing"),
            &gettext(app.locale, "Pick a song, album, or playlist"),
        );
        return;
    };
    cover(app, ui, &now);
    ui.add_space(GAP);
    heading(app, ui, &now);
    if now.is_episode {
        return;
    }
    lyrics_card(app, ui, &now);
    artist_card(app, ui, &now);
}

/// The cover, as wide as the panel. A click opens the album or the show.
fn cover(app: &mut App, ui: &mut egui::Ui, now: &NowPlaying) {
    let palette = app.palette;
    let (rect, response) =
        ui.allocate_exact_size(Vec2::splat(ui.available_width()), Sense::click());
    widgets::paint_shadow(ui, &palette, rect, CARD_RADIUS);
    widgets::playing_cover(
        ui,
        &palette,
        app.backend.art(),
        "now-playing-panel",
        now.art_url.as_deref().or(now.art_small.as_deref()),
        rect,
        CARD_RADIUS,
    );
    let page = match (&now.album_id, &now.show_id) {
        (Some(id), _) => Page::Album(id.clone()),
        (None, Some(id)) => Page::Show(id.clone()),
        (None, None) => return,
    };
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::Role::Button, true, now.album_name.as_str())
    });
    theme::focus_ring(ui, &response);
    if response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
    {
        app.actions.push(Action::Open(page));
    }
}

/// The title and artists, with the heart beside them.
fn heading(app: &mut App, ui: &mut egui::Ui, now: &NowPlaying) {
    let palette = app.palette;
    let locale = app.locale;
    let heart = if now.is_episode { 0.0 } else { 40.0 };
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let words = ui.available_width() - heart;
        ui.allocate_ui_with_layout(vec2(words, 0.0), egui::Layout::top_down(Align::Min), |ui| {
            ui.set_width(words);
            ui.spacing_mut().item_spacing.y = 4.0;
            super::lyrics::clickable_track_text(
                app,
                ui,
                now,
                palette.text,
                theme::regular(15.0),
                palette.secondary,
                Align::Min,
            );
            // The artists sit in a row of their own that takes no room.
            ui.add_space(20.0);
        });
        if now.is_episode {
            return;
        }
        let saved = app.is_saved(&now.uri).unwrap_or(false);
        let (icon, color, hover, tooltip) = if saved {
            (
                Icon::HeartFilled,
                palette.accent,
                palette.accent_hover,
                gettext(locale, "Remove from Liked Songs"),
            )
        } else {
            (
                Icon::Heart,
                palette.secondary,
                palette.text,
                gettext(locale, "Save to Liked Songs"),
            )
        };
        if theme::icon_button(ui, icon, 20.0, color, hover, &tooltip).clicked() {
            app.actions.push(Action::ToggleSaved(now.uri.clone()));
        }
    });
}

/// The words around the line being sung, on a card in the cover's colour.
/// A song without words has no card.
fn lyrics_card(app: &mut App, ui: &mut egui::Ui, now: &NowPlaying) {
    let palette = app.palette;
    let locale = app.locale;
    let lyrics = match &app.lyrics {
        Loadable::NotLoaded | Loadable::Loading if app.network_reachable => None,
        Loadable::Loaded(Some(lyrics)) if !lyrics.instrumental && !lyrics.lines.is_empty() => {
            Some(lyrics.clone())
        }
        _ => return,
    };
    let fill = app.now_playing_tint().map_or(palette.surface, |tint| {
        super::blend(palette.surface, tint, CARD_TINT)
    });
    ui.add_space(GAP);
    card(fill).inner_margin(CARD_PADDING).show(ui, |ui| {
        ui.set_width(ui.available_width());
        egui::Sides::new().shrink_left().show(
            ui,
            |ui| {
                theme::text(
                    ui,
                    gettext(locale, "Lyrics"),
                    theme::bold(15.0),
                    palette.text,
                );
            },
            |ui| {
                let quiet = palette.text.gamma_multiply(0.7);
                if theme::icon_button(
                    ui,
                    Icon::Expand,
                    16.0,
                    quiet,
                    palette.text,
                    &gettext(locale, "Full screen lyrics"),
                )
                .clicked()
                {
                    app.actions.push(Action::SetLyricsFullscreen(true));
                }
                if theme::icon_button(
                    ui,
                    Icon::Mic,
                    16.0,
                    quiet,
                    palette.text,
                    &gettext(locale, "Lyrics"),
                )
                .clicked()
                {
                    app.actions.push(Action::ToggleLyricsPanel);
                }
            },
        );
        ui.add_space(8.0);
        match lyrics {
            Some(lyrics) => words(app, ui, now, &lyrics, fill),
            None => {
                let (rect, _) = ui
                    .allocate_exact_size(vec2(ui.available_width(), WORDS_HEIGHT), Sense::hover());
                let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(rect));
                widgets::loading_row(&mut inner, &palette, locale);
            }
        }
    });
}

/// How far down the words the card's window starts, so the line at `sung`
/// (its top and bottom) sits a little below its top, without leaving the
/// first or last line.
fn window_top(sung: Option<(f32, f32)>, total: f32, window: f32) -> f32 {
    let Some((top, bottom)) = sung else {
        return 0.0;
    };
    ((top + bottom) / 2.0 - window * 0.3).clamp(0.0, (total - window).max(0.0))
}

fn words(
    app: &mut App,
    ui: &mut egui::Ui,
    now: &NowPlaying,
    lyrics: &crate::lyrics::Lyrics,
    fill: Color32,
) {
    let palette = app.palette;
    let active = lyrics.active_line(now.position_ms);
    let id = egui::Id::unique("now-playing-words");
    let width = ui.available_width();
    let quiet = palette.text.gamma_multiply(0.5);
    let mut lines = Vec::with_capacity(lyrics.lines.len());
    let mut total = 0.0;
    for (index, line) in lyrics.lines.iter().enumerate() {
        // A timed line with no words is the band playing on.
        let text = if line.text.is_empty() && lyrics.synced {
            "\u{266a}"
        } else {
            line.text.as_str()
        };
        // Without timing no line stands out, so all of them are bright.
        let color = if lyrics.synced && active != Some(index) {
            quiet
        } else {
            palette.text
        };
        let galley = crate::bidi::layout(
            ui.painter(),
            text,
            theme::bold(LINE_SIZE),
            color,
            width,
            usize::MAX,
            None,
        );
        let height = galley.size().y;
        lines.push((total, galley, color));
        total += height + LINE_GAP;
    }
    total -= LINE_GAP;
    let height = total.min(WORDS_HEIGHT);
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let sung = active
        .and_then(|index| lines.get(index))
        .map(|(top, galley, _)| (*top, top + galley.size().y));
    // A new song starts where its words are rather than gliding there.
    let top = ui.ctx().animate_value_with_time(
        id.with(&now.uri),
        window_top(sung, total, height),
        crate::motion::seconds(ui.ctx(), LINE_MOVE_SECONDS),
    );
    let painter = ui.painter_at(rect);
    for (index, (offset, galley, color)) in lines.into_iter().enumerate() {
        let at = Rect::from_min_size(
            pos2(rect.left(), rect.top() + offset - top),
            vec2(width, galley.size().y),
        );
        if !at.intersects(rect) {
            continue;
        }
        let mut color = color;
        if lyrics.synced
            && let Some(at_ms) = lyrics.lines[index].at_ms
        {
            let response = ui
                .interact(at.intersect(rect), id.with(index), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            if response.hovered() {
                color = palette.text;
            }
            if response.clicked() {
                app.actions.push(Action::Seek(at_ms));
            }
        }
        let from = crate::bidi::galley_pos(at, &galley);
        painter.galley_with_override_text_color(from, galley, color);
    }
    let clear = fill.gamma_multiply(0.0);
    if top > 0.5 {
        let edge = Rect::from_min_size(rect.min, vec2(width, WORDS_FADE));
        widgets::paint_vertical_gradient(ui, edge, fill, clear);
    }
    if top + height < total - 0.5 {
        let edge = Rect::from_min_max(pos2(rect.left(), rect.bottom() - WORDS_FADE), rect.max);
        widgets::paint_vertical_gradient(ui, edge, clear, fill);
    }
    // Be there when the next line starts, unless nobody can see it.
    if now.playing
        && lyrics.synced
        && app.visualiser_fps().is_some()
        && let Some(next) = lyrics
            .lines
            .get(active.map_or(0, |index| index + 1))
            .and_then(|line| line.at_ms)
    {
        let wait = u64::from(next.saturating_sub(now.position_ms)) + 1;
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(wait));
    }
}

/// The first artist: a picture, how many people listen, and a biography.
fn artist_card(app: &mut App, ui: &mut egui::Ui, now: &NowPlaying) {
    let Some(artist) = now.artists.first() else {
        return;
    };
    let Some(id) = artist.id.clone() else {
        return;
    };
    let palette = app.palette;
    let locale = app.locale;
    let uri = format!("spotify:artist:{id}");
    // The overview the artist's page reads holds all of it, and is asked for
    // once until it is ten minutes old.
    app.actions.push(Action::RequestPlayCounts(uri.clone()));
    let about = app.artist_abouts.get(&uri).cloned().unwrap_or_default();
    let picture = about.image_url.or_else(|| {
        app.known_artist(&id)
            .and_then(|artist| pick_image(&artist.images, 640))
            .map(str::to_owned)
    });
    ui.add_space(GAP);
    card(palette.surface).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 0.0;
        let mut open = false;
        if let Some(picture) = picture {
            let width = ui.available_width();
            let (rect, response) =
                ui.allocate_exact_size(vec2(width, width * ARTIST_PICTURE), Sense::click());
            widgets::paint_cover(
                ui,
                &palette,
                Some(&picture),
                rect,
                CARD_RADIUS,
                Icon::User,
                Some(app.backend.art()),
            );
            // The card's colour rises into the picture, and squares its
            // lower corners off against the words below.
            let shade = Rect::from_min_max(
                pos2(rect.left(), rect.bottom() - rect.height() * 0.45),
                rect.max,
            );
            widgets::paint_vertical_gradient(
                ui,
                shade,
                palette.surface.gamma_multiply(0.0),
                palette.surface,
            );
            open |= response
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked();
        }
        Frame::new()
            .inner_margin(Margin::same(CARD_PADDING))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                theme::text(
                    ui,
                    gettext(locale, "Artist"),
                    theme::medium(12.0),
                    palette.secondary,
                );
                ui.add_space(4.0);
                open |= theme::link(ui, &artist.name, theme::bold(18.0), palette.text).clicked();
                ui.add_space(8.0);
                let listeners = app.play_counts.get(&uri).copied();
                let following = app.is_saved(&uri);
                egui::Sides::new().shrink_left().show(
                    ui,
                    |ui| {
                        if let Some(listeners) = listeners {
                            theme::text(
                                ui,
                                super::artist::monthly_listeners_label(locale, listeners),
                                theme::regular(13.0),
                                palette.secondary,
                            );
                        }
                    },
                    |ui| {
                        let Some(following) = following else {
                            return;
                        };
                        let label = if following {
                            pgettext(locale, "artist", "Following")
                        } else {
                            pgettext(locale, "artist", "Follow")
                        };
                        if theme::pill_button(ui, &palette, &label, false).clicked() {
                            app.actions.push(Action::ToggleSaved(uri.clone()));
                        }
                    },
                );
                if let Some(biography) = &about.biography {
                    ui.add_space(12.0);
                    self::biography(app, ui, &uri, biography);
                }
            });
        if open {
            app.actions.push(Action::Open(Page::Artist(id.clone())));
        }
    });
}

/// A biography, its first lines until the listener asks for the rest.
fn biography(app: &App, ui: &mut egui::Ui, uri: &str, text: &str) {
    let palette = app.palette;
    let whole_id = egui::Id::unique(("now-playing-biography", uri));
    let whole = ui
        .data(|data| data.get_temp::<bool>(whole_id))
        .unwrap_or(false);
    let layout = |rows| {
        crate::bidi::layout(
            ui.painter(),
            text,
            theme::regular(13.0),
            palette.secondary,
            ui.available_width(),
            rows,
            Some('…'),
        )
    };
    let galley = layout(if whole { usize::MAX } else { BIOGRAPHY_ROWS });
    let cut = galley.elided;
    ui.add(egui::Label::new(galley));
    if !cut && !whole {
        return;
    }
    ui.add_space(8.0);
    let label = if whole {
        gettext(app.locale, "Show less")
    } else {
        gettext(app.locale, "See more")
    };
    if theme::link(ui, label.as_ref(), theme::medium(13.0), palette.text).clicked() {
        ui.data_mut(|data| data.insert_temp(whole_id, !whole));
    }
}

fn card(fill: Color32) -> Frame {
    Frame::new()
        .fill(fill)
        .corner_radius(CornerRadius::same(CARD_RADIUS as u8))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_words_follow_the_song_between_the_first_and_last_line() {
        assert_eq!(window_top(None, 900.0, 200.0), 0.0);
        assert_eq!(window_top(Some((0.0, 24.0)), 900.0, 200.0), 0.0);
        assert_eq!(window_top(Some((400.0, 424.0)), 900.0, 200.0), 352.0);
        assert_eq!(window_top(Some((876.0, 900.0)), 900.0, 200.0), 700.0);
        // Words shorter than the window stay put.
        assert_eq!(window_top(Some((76.0, 100.0)), 100.0, 200.0), 0.0);
    }
}
