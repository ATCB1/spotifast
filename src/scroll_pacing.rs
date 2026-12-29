//! Evens out how far a page moves from one frame to the next on macOS.
//!
//! A trackpad, or a mouse whose driver smooths its wheel, sends a stream of
//! small steps that is not in step with the display. At 120 Hz one frame
//! gets two of them and the next none, so a steady swipe moves the page
//! 0, 2, 1, 0, 2 steps: every frame is on time and the page still judders.
//! A plain wheel has the opposite trouble: egui starts each notch at its
//! full speed, so the page jumps before it glides.
//!
//! [`ScrollPacing`] passes the scrolling through a few short low-pass stages.
//! The distance scrolled stays exactly the same. A swipe trails the fingers
//! by about two frames at 120 Hz, and a notch eases in as well as out.

use egui::{Context, MouseWheelSource, Vec2};

/// How many stages the scrolling passes through. For the same delay, several
/// short stages even a stream out better than one long one.
const STAGES: usize = 4;
/// Time constant of each stage for a stream of steps, in seconds. Together
/// they make a swipe about 18 ms late at 120 Hz and its frames six times as
/// even; longer is smoother but starts to feel detached from the fingers.
const STREAM_TIME: f32 = 0.008;
/// The same for wheel notches, which egui already spreads over 0.1 s.
const NOTCH_TIME: f32 = 0.010;
/// Less than this many points left to scroll is scrolled at once.
const REST: f32 = 0.05;
/// How fast the display's own frame time is learnt from the frames.
const LEARNING: f32 = 0.05;

/// The scrolling of one window that has arrived but is not shown yet.
#[derive(Debug)]
pub struct ScrollPacing {
    enabled: bool,
    /// Points waiting in each stage.
    waiting: [Vec2; STAGES],
    /// Whether the latest scrolling came as wheel notches.
    notches: bool,
    /// The time between the display's refreshes, in seconds, as learnt from
    /// the frames of a scroll.
    refresh: f32,
}

impl Default for ScrollPacing {
    fn default() -> Self {
        Self::with(cfg!(target_os = "macos"))
    }
}

impl ScrollPacing {
    fn with(enabled: bool) -> Self {
        Self {
            enabled,
            waiting: [Vec2::ZERO; STAGES],
            notches: false,
            refresh: 1.0 / 120.0,
        }
    }

    /// Forgets the scrolling not shown yet.
    pub fn stop(&mut self) {
        self.waiting = [Vec2::ZERO; STAGES];
    }

    /// Replaces this frame's scrolling with its evened share. Call it once a
    /// pass, after whatever else changes the scrolling and before anything
    /// scrolls. With `reduced` motion the scrolling passes as it came.
    pub fn apply(&mut self, ctx: &Context, reduced: bool) {
        if !self.enabled || reduced {
            self.stop();
            return;
        }
        let (arrived, source, dt) = ctx.input(|input| {
            (
                input.smooth_scroll_delta,
                input.scroll_source(),
                input.stable_dt,
            )
        });
        if arrived != Vec2::ZERO {
            self.notches = source == Some(MouseWheelSource::Wheel);
        }
        // A redone pass shows the frame whose share was already scrolled.
        let shown = if ctx.current_pass_index() == 0 {
            self.step(arrived, dt)
        } else {
            self.waiting[0] += arrived;
            Vec2::ZERO
        };
        if shown != arrived {
            ctx.input_mut(|input| input.smooth_scroll_delta = shown);
        }
        if self.waiting != [Vec2::ZERO; STAGES] {
            ctx.request_repaint();
        }
    }

    /// How long each frame stays on the screen, learnt from how long the
    /// last ones took. A frame may start a few milliseconds early or late
    /// and is still shown on the display's beat, so taking its own time would
    /// put that wobble into the scrolling.
    fn frame_time(&mut self, dt: f32) -> f32 {
        // Only frames that follow one another tell of the display, and one
        // that took far too long tells little.
        if self.waiting != [Vec2::ZERO; STAGES] {
            let dt = dt.clamp(0.001, 2.0 * self.refresh);
            self.refresh += (dt - self.refresh) * LEARNING;
        }
        self.refresh
    }

    /// Takes in what arrived this frame and gives out what to show.
    fn step(&mut self, arrived: Vec2, dt: f32) -> Vec2 {
        let time = if self.notches {
            NOTCH_TIME
        } else {
            STREAM_TIME
        };
        let share = 1.0 - (-self.frame_time(dt) / time).exp();
        let mut passed = arrived;
        for waiting in &mut self.waiting {
            *waiting += passed;
            passed = *waiting * share;
            *waiting -= passed;
        }
        let left = self.waiting.iter().map(|waiting| waiting.length());
        if arrived == Vec2::ZERO && left.sum::<f32>() < REST {
            for waiting in self.waiting {
                passed += waiting;
            }
            self.stop();
        }
        passed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, Modifiers, MouseWheelUnit, RawInput, TouchPhase, vec2};

    const FRAME: f32 = 1.0 / 120.0;

    fn unevenness(steps: &[f32]) -> f32 {
        let mean = steps.iter().sum::<f32>() / steps.len() as f32;
        let square = steps.iter().map(|step| (step - mean).powi(2)).sum::<f32>();
        (square / steps.len() as f32).sqrt() / mean.abs()
    }

    /// A steady swipe whose steps come two to one frame and none to the next.
    #[test]
    fn an_uneven_stream_moves_the_page_evenly() {
        let mut pacing = ScrollPacing::with(true);
        let arrived: Vec<f32> = (0..120)
            .map(|frame| if frame % 2 == 0 { 16.0 } else { 0.0 })
            .collect();
        let shown: Vec<f32> = arrived
            .iter()
            .map(|y| pacing.step(vec2(0.0, *y), FRAME).y)
            .collect();
        assert!(unevenness(&arrived[60..]) > 0.99);
        assert!(
            unevenness(&shown[60..]) < 0.06,
            "{}",
            unevenness(&shown[60..])
        );
    }

    /// Frames that start early and late by turns are shown on the display's
    /// beat all the same, so they leave no mark on an even swipe.
    #[test]
    fn a_wobble_in_the_frame_times_stays_out_of_the_scrolling() {
        let mut pacing = ScrollPacing::with(true);
        let shown: Vec<f32> = (0..120)
            .map(|frame| {
                let wobble = if frame % 2 == 0 { 0.002 } else { -0.002 };
                pacing.step(vec2(0.0, 8.0), FRAME + wobble).y
            })
            .collect();
        assert!((pacing.refresh - FRAME).abs() < 0.0005);
        assert!(
            unevenness(&shown[60..]) < 0.03,
            "{}",
            unevenness(&shown[60..])
        );
    }

    #[test]
    fn a_slower_display_is_learnt() {
        let mut pacing = ScrollPacing::with(true);
        for _ in 0..120 {
            pacing.step(vec2(0.0, 8.0), 1.0 / 60.0);
        }
        assert!((pacing.refresh - 1.0 / 60.0).abs() < 0.0005);
    }

    #[test]
    fn the_page_goes_as_far_as_the_input_and_then_rests() {
        for notches in [false, true] {
            let mut pacing = ScrollPacing::with(true);
            pacing.notches = notches;
            let mut shown = Vec2::ZERO;
            for arrived in [vec2(3.0, -40.0), vec2(0.0, -7.5), vec2(-1.0, 12.0)] {
                shown += pacing.step(arrived, FRAME);
            }
            let mut frames = 0;
            while pacing.waiting != [Vec2::ZERO; STAGES] {
                shown += pacing.step(Vec2::ZERO, FRAME);
                frames += 1;
                assert!(frames < 30, "it settles within a quarter of a second");
            }
            assert!((shown - vec2(2.0, -35.5)).length() < 0.01, "{shown:?}");
        }
    }

    #[test]
    fn a_swipe_trails_the_fingers_by_about_two_frames() {
        let mut pacing = ScrollPacing::with(true);
        let step = 8.0;
        let mut behind = 0.0;
        for _ in 0..120 {
            behind += step - pacing.step(vec2(0.0, step), FRAME).y;
        }
        assert!(behind / step < 2.3, "{} frames", behind / step);
    }

    #[test]
    fn a_notch_eases_in() {
        let mut pacing = ScrollPacing::with(true);
        pacing.notches = true;
        let first = pacing.step(vec2(0.0, 40.0), FRAME).y;
        let second = pacing.step(Vec2::ZERO, FRAME).y;
        assert!(first < second, "{first} then {second}");
    }

    /// Runs one frame of `ctx` with a trackpad step of `delta`, and gives
    /// back what a scroll area would see in each of its passes.
    fn frame(
        ctx: &Context,
        pacing: &mut ScrollPacing,
        delta: Option<f32>,
        reduced: bool,
        redo: bool,
    ) -> Vec<f32> {
        let events = delta
            .map(|y| Event::MouseWheel {
                unit: MouseWheelUnit::Point,
                delta: vec2(0.0, y),
                phase: TouchPhase::Move,
                source: MouseWheelSource::Trackpad,
                modifiers: Modifiers::NONE,
            })
            .into_iter()
            .collect();
        let mut seen = Vec::new();
        let input = RawInput {
            events,
            ..RawInput::default()
        };
        let mut output = ctx.run_ui(input, |ui| {
            pacing.apply(ui.ctx(), reduced);
            seen.push(ui.input(|input| input.smooth_scroll_delta.y));
            if redo && ui.ctx().current_pass_index() == 0 {
                ui.ctx().request_discard("test");
            }
        });
        output.textures_delta.clear();
        seen
    }

    #[test]
    fn a_redone_pass_scrolls_nothing_twice() {
        let ctx = Context::default();
        let mut pacing = ScrollPacing::with(true);
        let mut shown = 0.0;
        let passes = frame(&ctx, &mut pacing, Some(6.0), false, true);
        assert_eq!(passes.len(), 2);
        assert_eq!(passes[1], 0.0);
        shown += passes[0];
        for _ in 0..30 {
            shown += frame(&ctx, &mut pacing, None, false, false)
                .iter()
                .sum::<f32>();
        }
        assert!((shown - 6.0).abs() < 0.01, "{shown}");
    }

    #[test]
    fn less_motion_and_other_systems_scroll_as_before() {
        for (enabled, reduced) in [(true, true), (false, false)] {
            let ctx = Context::default();
            let mut pacing = ScrollPacing::with(enabled);
            let passes = frame(&ctx, &mut pacing, Some(6.0), reduced, false);
            assert_eq!(passes, [6.0]);
            assert_eq!(pacing.waiting, [Vec2::ZERO; STAGES]);
        }
    }
}
