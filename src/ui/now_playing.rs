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
/// How long the words take to move to the next line, in seconds.
const LINE_MOVE_SECONDS: f32 = 0.3;
/// The artist's picture, its height as a share of its width.
const ARTIST_PICTURE: f32 = 0.72;
/// How much of the picture, from its foot up, fades into the card.
const ARTIST_PICTURE_FADE: f32 = 0.25;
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
        let mut lyrics = false;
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
                // The same place in the Lyrics panel comes back here.
                let wordless = app.lyrics_wordless();
                ui.add_enabled_ui(!wordless, |ui| {
                    lyrics = theme::icon_button(
                        ui,
                        Icon::Mic,
                        18.0,
                        palette.secondary,
                        palette.text,
                        &if wordless {
                            gettext(locale, "No lyrics for this song")
                        } else {
                            gettext(locale, "Show the lyrics")
                        },
                    )
                    .clicked();
                });
            },
        );
        if close {
            app.actions.push(Action::ToggleNowPlayingPanel);
        }
        if lyrics {
            app.actions.push(Action::ToggleLyricsPanel);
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
            Some(lyrics) => words(app, ui, now, &lyrics),
            None => {
                let (rect, _) = ui
                    .allocate_exact_size(vec2(ui.available_width(), WORDS_HEIGHT), Sense::hover());
                let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(rect));
                widgets::loading_row(&mut inner, &palette, locale);
            }
        }
    });
}

/// How far down the words the card's window starts, for `lines` given by
/// their tops and bottoms: at the line before the one being sung, so both
/// are whole, but no further than the first line from which the rest fits.
fn window_top(lines: &[(f32, f32)], active: Option<usize>, window: f32) -> f32 {
    let (Some(active), Some((_, end))) = (active, lines.last()) else {
        return 0.0;
    };
    let Some(&(sung, sung_bottom)) = lines.get(active) else {
        return 0.0;
    };
    let before = lines[active.saturating_sub(1)].0;
    let start = if sung_bottom - before <= window {
        before
    } else {
        sung
    };
    let last_start = lines
        .iter()
        .map(|(top, _)| *top)
        .find(|top| end - top <= window)
        .unwrap_or(sung);
    start.min(last_start)
}

/// Whether the line from `top` to `bottom` is whole in the window that
/// starts at `start`. The window's first line always counts, however tall.
fn whole_line((top, bottom): (f32, f32), start: f32, window: f32) -> bool {
    top >= start - 0.5 && (bottom <= start + window + 0.5 || top <= start + 0.5)
}

fn words(app: &mut App, ui: &mut egui::Ui, now: &NowPlaying, lyrics: &crate::lyrics::Lyrics) {
    let palette = app.palette;
    let active = lyrics.active_line(now.position_ms);
    let id = egui::Id::unique("now-playing-words");
    let width = ui.available_width();
    let quiet = palette.text.gamma_multiply(0.6);
    let mut lines = Vec::with_capacity(lyrics.lines.len());
    let mut spans = Vec::with_capacity(lyrics.lines.len());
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
        lines.push((galley, color));
        spans.push((total, total + height));
        total += height + LINE_GAP;
    }
    total -= LINE_GAP;
    let height = total.min(WORDS_HEIGHT);
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let start = window_top(&spans, active, height);
    // A new song starts where its words are rather than gliding there.
    let top = ui.ctx().animate_value_with_time(
        id.with(&now.uri),
        start,
        crate::motion::seconds(ui.ctx(), LINE_MOVE_SECONDS),
    );
    let painter = ui.painter_at(rect);
    for (index, (galley, color)) in lines.into_iter().enumerate() {
        let span = spans[index];
        let at = Rect::from_min_size(
            pos2(rect.left(), rect.top() + span.0 - top),
            vec2(width, galley.size().y),
        );
        if !at.intersects(rect) {
            continue;
        }
        // A line shows whole or not at all, so none is cut off or shaded.
        let shown = ui.ctx().animate_bool_with_time(
            id.with((&now.uri, index)),
            whole_line(span, start, height),
            crate::motion::seconds(ui.ctx(), LINE_MOVE_SECONDS),
        );
        if shown <= 0.0 {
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
        painter.galley_with_override_text_color(from, galley, color.gamma_multiply(shown));
    }
    // Be there when the next line starts, unless nobody can see it.
    if now.playing
        && lyrics.synced
        && app.live_fps().is_some()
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
                pos2(
                    rect.left(),
                    rect.bottom() - rect.height() * ARTIST_PICTURE_FADE,
                ),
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

    /// Lines `heights` tall, as their tops and bottoms.
    fn lines(heights: &[f32]) -> Vec<(f32, f32)> {
        let mut top = 0.0;
        heights
            .iter()
            .map(|height| {
                let line = (top, top + height);
                top += height + LINE_GAP;
                line
            })
            .collect()
    }

    #[test]
    fn the_words_follow_the_song_from_the_line_before_it() {
        // Ten lines, 34 points apart; five and a bit fit the window.
        let ten = lines(&[24.0; 10]);
        assert_eq!(window_top(&ten, None, 180.0), 0.0);
        assert_eq!(window_top(&ten, Some(0), 180.0), 0.0);
        assert_eq!(window_top(&ten, Some(1), 180.0), 0.0);
        assert_eq!(window_top(&ten, Some(4), 180.0), 102.0);
        // The last lines stay together at the end.
        assert_eq!(window_top(&ten, Some(8), 180.0), 170.0);
        assert_eq!(window_top(&ten, Some(9), 180.0), 170.0);
        assert_eq!(window_top(&lines(&[24.0; 3]), Some(2), 180.0), 0.0);
    }

    #[test]
    fn the_line_being_sung_is_always_whole() {
        for heights in [
            vec![24.0; 12],
            vec![24.0, 120.0, 120.0, 48.0, 24.0, 120.0],
            vec![300.0, 24.0, 300.0],
        ] {
            let lines = lines(&heights);
            for active in 0..lines.len() {
                let start = window_top(&lines, Some(active), 200.0);
                assert!(
                    whole_line(lines[active], start, 200.0),
                    "line {active} of {heights:?} from {start}"
                );
            }
        }
        // A line that would be cut off at the foot does not show.
        assert!(!whole_line((170.0, 194.0), 0.0, 180.0));
        assert!(!whole_line((0.0, 24.0), 34.0, 180.0));
    }
}
