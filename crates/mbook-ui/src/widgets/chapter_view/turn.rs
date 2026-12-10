//! How a page is drawn while it gives way to another.
//!
//! The text of a chapter is one list of the Kit, which shows one place of
//! the text at a time. While a page is turned, a second view of the same
//! text, the ghost, draws the page that was shown, and the view itself
//! already shows the page turned to, where it is laid out and looked at as
//! any page is. Each is drawn on a leaf of paper as wide as the stage:
//!
//! - a turn to the next page lifts the leaf that was shown off to the left,
//!   over the next one, casting its shadow on it;
//! - a turn back lays the leaf before it down again from the left, over the
//!   one that was shown;
//! - a jump to a page elsewhere, by a link or the contents, fades the page
//!   that was shown into the other;
//! - a text shown with no page before it fades in.
//!
//! A turn waits, with the ghost over the page, until the page turned to is
//! laid out and divided between its rows, so that it never shows half made.

use std::f32::consts::PI;
use std::time::Duration;

use gpui_kit::base::motion::Interpolate;

use super::Direction;

/// How long a page takes to be turned.
pub(super) const TURN: Duration = Duration::from_millis(380);
/// How long a page takes to fade into one elsewhere.
const JUMP: Duration = Duration::from_millis(220);
/// How long a text shown with no page before it takes to fade in.
const APPEAR: Duration = Duration::from_millis(180);

/// How the page that is shown gives way to another.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Way {
    /// To the page next to it, in this or the neighbouring chapter.
    Turn(Direction),
    /// To a page elsewhere.
    Jump,
    /// To a text shown for the first time, with no page before it.
    Appear,
}

impl Way {
    pub(super) fn duration(self) -> Duration {
        match self {
            Self::Turn(_) => TURN,
            Self::Jump => JUMP,
            Self::Appear => APPEAR,
        }
    }
}

/// How far a turn has gone, from 0 to 1, for the motion of the Kit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Progress(pub(super) f32);

impl Interpolate for Progress {
    fn interpolate(&self, target: &Self, progress: f32) -> Self {
        Self(self.0 + (target.0 - self.0) * progress)
    }
}

/// How one leaf is drawn.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Leaf {
    /// How far it is moved to the right, in pixels.
    pub(super) x: f32,
    pub(super) opacity: f32,
    /// How strong the shadow it casts is, from 0 to 1.
    pub(super) shadow: f32,
}

/// A leaf at rest.
pub(super) const STILL: Leaf = Leaf {
    x: 0.0,
    opacity: 1.0,
    shadow: 0.0,
};

/// The leaves of a frame: the page that is shown, and the ghost when it is
/// drawn.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Layers {
    pub(super) page: Leaf,
    pub(super) ghost: Option<Leaf>,
    /// Whether the ghost lies over the page.
    pub(super) ghost_above: bool,
}

/// The leaves of a change of page of `way` that has gone `progress` of its
/// way, on a stage `width` pixels wide. A change that is `held` waits for
/// its page, which lies under the ghost meanwhile.
pub(super) fn layers(way: Option<Way>, progress: f32, held: bool, width: f32) -> Layers {
    let done = progress.clamp(0.0, 1.0);
    // A leaf casts the most shadow half way, when it is lifted highest.
    let lift = (done * PI).sin();
    let alone = |page| Layers {
        page,
        ghost: None,
        ghost_above: false,
    };
    match way {
        None => alone(STILL),
        // The page is hidden until it is settled; it fades in after.
        Some(Way::Appear) => alone(Leaf {
            opacity: if held { 1.0 } else { done },
            ..STILL
        }),
        Some(_) if held => Layers {
            page: STILL,
            ghost: Some(STILL),
            ghost_above: true,
        },
        Some(Way::Jump) => Layers {
            page: STILL,
            ghost: Some(Leaf {
                opacity: 1.0 - done,
                ..STILL
            }),
            ghost_above: true,
        },
        Some(Way::Turn(Direction::Forward)) => Layers {
            page: STILL,
            ghost: Some(Leaf {
                x: -width * done,
                shadow: lift,
                ..STILL
            }),
            ghost_above: true,
        },
        Some(Way::Turn(Direction::Back)) => Layers {
            page: Leaf {
                x: -width * (1.0 - done),
                shadow: lift,
                ..STILL
            },
            ghost: Some(STILL),
            ghost_above: false,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WIDTH: f32 = 800.0;

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-4
    }

    #[test]
    fn a_page_at_rest_is_one_still_leaf() {
        let layers = layers(None, 0.3, false, WIDTH);
        assert_eq!(layers.page, STILL);
        assert_eq!(layers.ghost, None);
    }

    #[test]
    fn a_page_turned_forward_is_lifted_off_to_the_left_over_the_next() {
        let start = layers(Some(Way::Turn(Direction::Forward)), 0.0, false, WIDTH);
        assert!(start.ghost_above);
        assert_eq!(start.ghost.map(|ghost| ghost.x), Some(0.0));
        assert_eq!(start.page, STILL);

        let half = layers(Some(Way::Turn(Direction::Forward)), 0.5, false, WIDTH);
        let ghost = half.ghost.unwrap();
        assert!(close(ghost.x, -400.0));
        assert!(close(ghost.shadow, 1.0));
        assert_eq!(half.page, STILL);

        let end = layers(Some(Way::Turn(Direction::Forward)), 1.0, false, WIDTH);
        assert!(close(end.ghost.unwrap().x, -WIDTH));
        assert!(close(end.ghost.unwrap().shadow, 0.0));
    }

    #[test]
    fn a_page_turned_back_is_laid_down_from_the_left_over_the_one_shown() {
        let start = layers(Some(Way::Turn(Direction::Back)), 0.0, false, WIDTH);
        assert!(!start.ghost_above);
        assert!(close(start.page.x, -WIDTH));
        assert_eq!(start.ghost, Some(STILL));

        let half = layers(Some(Way::Turn(Direction::Back)), 0.5, false, WIDTH);
        assert!(close(half.page.x, -400.0));
        assert!(close(half.page.shadow, 1.0));

        let end = layers(Some(Way::Turn(Direction::Back)), 1.0, false, WIDTH);
        assert!(close(end.page.x, 0.0));
        assert!(close(end.page.shadow, 0.0));
    }

    #[test]
    fn a_held_turn_covers_the_page_with_the_one_that_was_shown() {
        for way in [
            Way::Turn(Direction::Forward),
            Way::Turn(Direction::Back),
            Way::Jump,
        ] {
            let held = layers(Some(way), 0.7, true, WIDTH);
            assert_eq!(held.page, STILL, "{way:?}");
            assert_eq!(held.ghost, Some(STILL), "{way:?}");
            assert!(held.ghost_above, "{way:?}");
        }
    }

    #[test]
    fn a_jump_fades_the_page_that_was_shown_into_the_other() {
        let half = layers(Some(Way::Jump), 0.25, false, WIDTH);
        assert!(half.ghost_above);
        assert!(close(half.ghost.unwrap().opacity, 0.75));
        assert_eq!(half.page, STILL);
    }

    #[test]
    fn a_text_shown_first_fades_in_once_it_is_settled() {
        let held = layers(Some(Way::Appear), 0.0, true, WIDTH);
        assert!(close(held.page.opacity, 1.0));
        let half = layers(Some(Way::Appear), 0.5, false, WIDTH);
        assert!(close(half.page.opacity, 0.5));
        assert_eq!(half.ghost, None);
    }

    #[test]
    fn progress_out_of_its_range_is_held_at_the_ends() {
        let past = layers(Some(Way::Turn(Direction::Forward)), 1.5, false, WIDTH);
        assert!(close(past.ghost.unwrap().x, -WIDTH));
        let before = layers(Some(Way::Turn(Direction::Back)), -1.0, false, WIDTH);
        assert!(close(before.page.x, -WIDTH));
    }

    #[test]
    fn a_turn_takes_longer_than_a_jump_and_a_jump_than_an_appearance() {
        assert!(Way::Turn(Direction::Forward).duration() > Way::Jump.duration());
        assert!(Way::Jump.duration() > Way::Appear.duration());
    }

    #[test]
    fn progress_is_interpolated_on_a_straight_line() {
        assert_eq!(
            Progress(0.0).interpolate(&Progress(1.0), 0.25),
            Progress(0.25)
        );
        assert_eq!(
            Progress(0.5).interpolate(&Progress(1.0), 1.0),
            Progress(1.0)
        );
    }
}
