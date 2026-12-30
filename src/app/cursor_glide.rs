//! Smooth cursor movement (Settings → Terminal → Smooth movement, off by default): the cursor
//! of the pane that has the keyboard glides to its new cell instead of appearing there. Only
//! the cursor moves. Cells, their colours and the input method's anchor are where the program
//! put them on the frame that brings them.
//!
//! The poll hook owns the motion, on Rune's clock, so it does not depend on Animation style,
//! which is for chrome. It asks for the next frame only while the cursor is on its way, so a
//! cursor at rest costs no timer and no frame. The cursor lands at once, without a glide, when
//! it changes for another reason than the program moving it: another pane takes the keyboard,
//! the pane or its font changes size, the program changes screen, or the person scrolls. It
//! never glides under the system's reduced-motion setting or in a window that is not focused
//! and on screen.
//!
//! Cursor shader (off by default) is a second spring from the same cell to the same cell, a
//! slower one: the trail reaches from it to the cursor and is gone when it arrives. It keeps
//! every rule above, and does not need Smooth movement. Settings → Terminal has a sample of
//! its own to try it in, which no terminal sees.
use super::{
    term::Trail,
    workspace::{HostId, Workspace},
};
use rex_rune::settings::terminal::CursorShader;
use rune::Tx;
use std::time::Duration;

/// How fast the glide closes in, per second: about nine tenths of the way in 90 ms.
const RATE: f64 = 45.;
/// The same for a trail's far end: about nine tenths of the way in 280 ms.
const TRAIL_RATE: f64 = 14.;
/// A cursor this close to its cell, in cells, is there.
const NEAR: f64 = 0.02;

/// What a cursor's position is measured in. A cursor whose ground changed did not move.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ground {
    /// The size of a cell in points.
    pub cell: (f32, f32),
    /// The columns and rows the pane shows.
    pub shown: (usize, usize),
    /// The columns and rows of the program's screen.
    pub screen: (u16, u16),
    pub alt_screen: bool,
    /// The display row at the top of the pane (scrollback and crop origin).
    pub start: usize,
}

/// A pane, by its host and block.
type Pane = (HostId, String);

/// One axis of a critically damped spring: where it is and how fast it goes, in cells.
#[derive(Clone, Copy, Debug, Default)]
struct Axis {
    at: f64,
    speed: f64,
}

impl Axis {
    fn rest(at: f64) -> Self {
        Self { at, speed: 0. }
    }

    /// `dt` seconds nearer to `target`: the exact solution, so the path is the same at any
    /// frame rate, and a target that changes on the way bends it without a jump in speed.
    fn step(&mut self, target: f64, rate: f64, dt: f64) {
        let away = self.at - target;
        let drive = self.speed + rate * away;
        let decay = (-rate * dt).exp();
        self.at = target + (away + drive * dt) * decay;
        self.speed = (self.speed - rate * drive * dt) * decay;
    }

    /// Keeps the speed from carrying the axis past a new target. A critically damped spring
    /// crosses its target only when `at - target` and `speed + rate * (at - target)` have
    /// opposite signs, so clamping the speed to that boundary keeps a retarget on one side.
    fn aim(&mut self, target: f64, rate: f64) {
        let away = self.at - target;
        let limit = -rate * away;
        if away > 0. {
            self.speed = self.speed.max(limit);
        } else if away < 0. {
            self.speed = self.speed.min(limit);
        } else {
            self.speed = 0.;
        }
    }

    fn near(self, target: f64, rate: f64) -> bool {
        (self.at - target).abs() < NEAR && self.speed.abs() < NEAR * rate
    }
}

/// A point that follows the cursor's cell.
#[derive(Clone, Copy, Debug)]
struct Point {
    x: Axis,
    y: Axis,
    rate: f64,
}

impl Point {
    fn rest((x, y): (f64, f64), rate: f64) -> Self {
        Self {
            x: Axis::rest(x),
            y: Axis::rest(y),
            rate,
        }
    }

    /// Turns to a new cell, or is there at once where it does not move.
    fn aim(&mut self, to: (f64, f64), moves: bool) {
        if moves {
            self.x.aim(to.0, self.rate);
            self.y.aim(to.1, self.rate);
        } else {
            *self = Self::rest(to, self.rate);
        }
    }

    /// True once it is on `to`, exactly.
    fn step(&mut self, to: (f64, f64), dt: f64) -> bool {
        self.x.step(to.0, self.rate, dt);
        self.y.step(to.1, self.rate, dt);
        let there = self.x.near(to.0, self.rate) && self.y.near(to.1, self.rate);
        if there {
            *self = Self::rest(to, self.rate);
        }
        there
    }

    fn at(self) -> (f32, f32) {
        (self.x.at as f32, self.y.at as f32)
    }
}

struct Glide {
    pane: Pane,
    ground: Ground,
    /// The cursor's cell: column and row from the pane's top.
    target: (u16, u16),
    predicted: bool,
    /// Where the cursor is drawn.
    head: Point,
    /// The trail's far end.
    tail: Point,
    /// The clock at the last step while either moves; none at rest.
    stepped: Option<f64>,
}

/// A cursor that may move: its pane, its cell, its ground and whether the cell is predicted.
type Target = (Pane, (u16, u16), Ground, bool);

#[derive(Default)]
pub struct CursorGlide(Option<Glide>);

impl CursorGlide {
    fn moves(&self, pane: &Pane) -> Option<&Glide> {
        self.0
            .as_ref()
            .filter(|glide| glide.stepped.is_some() && glide.pane == *pane)
    }

    /// Where `pane` draws its cursor, in cells from its top left corner; none draws it on its
    /// own cell, including a glide at rest and a pane this glide does not track.
    pub fn at(&self, pane: &Pane) -> Option<(f32, f32)> {
        self.moves(pane).map(|glide| glide.head.at())
    }

    /// The trail `pane` draws behind its cursor now.
    pub fn trail(&self, pane: &Pane, shader: CursorShader) -> Option<Trail> {
        let glide = self.moves(pane)?;
        let tail = glide.tail.at();
        (shader != CursorShader::Off && tail != glide.head.at()).then(|| Trail {
            shader,
            tail,
            time: (glide.stepped.unwrap_or_default() % 100.) as f32,
        })
    }

    #[cfg(test)]
    pub fn tracks(&self, pane: &Pane) -> bool {
        self.0.as_ref().is_some_and(|glide| glide.pane == *pane)
    }

    #[cfg(test)]
    pub fn moving(&self) -> bool {
        self.0.as_ref().is_some_and(|glide| glide.stepped.is_some())
    }

    /// Steps to `clock` (seconds) and asks for the next frame while something moves. True when
    /// it has to be drawn somewhere else, so the view runs again.
    fn poll(
        &mut self,
        target: Option<Target>,
        glides: bool,
        trails: bool,
        clock: f64,
        tx: &mut Tx,
    ) -> bool {
        let Some((pane, target, ground, predicted)) = target else {
            // Gone in the middle of a glide, the cursor is on its cell in this frame.
            return self.0.take().is_some_and(|glide| glide.stepped.is_some());
        };
        let to = (f64::from(target.0), f64::from(target.1));
        let (head, tail) = (Point::rest(to, RATE), Point::rest(to, TRAIL_RATE));
        let glide = match &mut self.0 {
            Some(glide) if glide.pane == pane && glide.ground == ground => glide,
            other => {
                let moving = other.as_ref().is_some_and(|glide| glide.stepped.is_some());
                *other = Some(Glide {
                    pane,
                    ground,
                    target,
                    predicted,
                    head,
                    tail,
                    stepped: None,
                });
                return moving;
            }
        };
        if glide.predicted && !predicted && glide.target != target {
            let moving = glide.stepped.is_some();
            glide.target = target;
            glide.predicted = false;
            (glide.head, glide.tail) = (head, tail);
            glide.stepped = None;
            return moving;
        }
        glide.predicted = predicted;
        if glide.target != target {
            glide.target = target;
            glide.head.aim(to, glides);
            glide.tail.aim(to, trails);
            glide.stepped.get_or_insert(clock);
        }
        let Some(stepped) = glide.stepped else {
            return false;
        };
        let dt = (clock - stepped).max(0.);
        let landed = glide.head.step(to, dt);
        if glide.tail.step(to, dt) && landed {
            glide.stepped = None;
        } else {
            glide.stepped = Some(clock);
            tx.wake_after(Duration::ZERO);
        }
        true
    }
}

/// The sample cursor under Cursor shader in Settings → Terminal.
#[derive(Default)]
pub struct CursorDemo {
    /// The cell last clicked; none is the end of the sample's text.
    pub at: Option<(u16, u16)>,
    glide: CursorGlide,
}

/// What the sample says.
pub const DEMO: [&str; 2] = ["# Cursor trails", "Click anywhere to move the cursor."];

impl CursorDemo {
    /// The sample's stand-in for a pane.
    fn pane() -> Pane {
        (HostId(u64::MAX), String::new())
    }

    pub fn cell(&self) -> (u16, u16) {
        self.at.unwrap_or((DEMO[1].len() as u16, 1))
    }

    /// Where its cursor is drawn, in cells.
    pub fn drawn(&self) -> (f32, f32) {
        let cell = self.cell();
        self.glide
            .at(&Self::pane())
            .unwrap_or((cell.0.into(), cell.1.into()))
    }

    pub fn trail(&self, shader: CursorShader) -> Option<Trail> {
        self.glide.trail(&Self::pane(), shader)
    }
}

impl Workspace {
    /// Whether a cursor moves or leaves a trail now, wherever it is.
    fn cursors_move(&self, tx: &Tx) -> bool {
        let config = &self.settings.terminal;
        (config.cursor_glide || config.cursor_shader != CursorShader::Off)
            && self.window_focused
            && !self.cursor_blink.reduced_motion.get()
            && tx.window_visible()
    }

    /// The pane whose cursor may glide.
    fn glide_target(&self) -> Option<Target> {
        if self.panel.is_some() {
            return None;
        }
        let pane = self.focused_key()?;
        let (target, ground, predicted) = self
            .terminals
            .get(&pane)?
            .gliding_cursor(self.metrics().cell)?;
        Some((pane, target, ground, predicted))
    }

    /// The sample's cursor, while its page is open.
    fn demo_target(&self) -> Option<Target> {
        (self.settings.terminal.cursor_shader != CursorShader::Off && self.terminal_page_mounted())
            .then(|| {
                let ground = Ground {
                    cell: self.metrics().cell,
                    shown: (0, 0),
                    screen: (0, 0),
                    alt_screen: false,
                    start: 0,
                };
                (CursorDemo::pane(), self.cursor_demo.cell(), ground, false)
            })
    }

    /// Steps the pane's cursor and the Settings sample's. True when the view has to run again.
    pub(super) fn poll_cursor_glide(&mut self, clock: f64, tx: &mut Tx) -> bool {
        let config = &self.settings.terminal;
        let glides = config.cursor_glide;
        let trails = config.cursor_shader != CursorShader::Off;
        let (pane, demo) = if self.cursors_move(tx) {
            (self.glide_target(), self.demo_target())
        } else {
            (None, None)
        };
        let moved = self.cursor_glide.poll(pane, glides, trails, clock, tx);
        self.cursor_demo.glide.poll(demo, glides, trails, clock, tx) || moved
    }
}
