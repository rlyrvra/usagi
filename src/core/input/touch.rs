//! core/input/touch.rs (v2.0)
//!
//! Finger tracker: turns raylib's per-frame raw touch points into stable,
//! 1-based finger slots. Raylib identifies fingers by id (`GetTouchPointId`)
//! but hands them out through slot arrays that renumber whenever a finger
//! lifts — the Android backend compacts its arrays on lift
//! (`pointId[i] = pointId[i+1]`), and the web backend overwrites them from
//! the browser event. A game that tracked "slot 1" therefore suddenly reads
//! a different finger. The tracker keys everything on the per-finger id and
//! hands Lua a slot that means the same finger for as long as it is down.
//!
//! Rules (one `update` per frame, fed from `InputState::sample`):
//! - An id already in a slot keeps that slot; its position updates.
//! - A new id takes the lowest free slot, so a single-finger game can just
//!   read slot 1.
//! - The release frame reports `released` with the last position the finger
//!   had. The slot frees only on the frame after that, so a new finger can
//!   never claim the index on the release frame itself.
//! - An id returning while its slot is still freeing re-activates the same
//!   slot as a fresh press (platforms reuse ids across gestures).
//! - Ids beyond the free slots are ignored until a slot frees.
//! - Taps that start and end between two frames are missed. Accepted.
//!
//! Pure: no raylib types. The session reads raylib once per frame into
//! `RawTouch` values (window pixels; game-space conversion happens in the
//! snapshot, not here) and this module does the rest, headless-testable.

/// Maximum simultaneous fingers the engine tracks. Matches raylib's
/// `MAX_TOUCH_POINTS` (8 in our raylib 5.0 build). Exposed to Lua as
/// `input.MAX_TOUCHES`; finger slots are 1-based.
pub const MAX_TOUCHES: usize = 8;

/// One raw touch point as read from raylib this frame: the per-finger id
/// (`GetTouchPointId`) and the window-space position (`GetTouchPosition`).
#[derive(Copy, Clone, Default, Debug, PartialEq)]
pub struct RawTouch {
    pub id: i32,
    pub x: f32,
    pub y: f32,
}

/// One finger slot for this frame. Empty slots are all-`false` with a
/// meaningless position. A released slot stays `occupied` on its release
/// frame only, still carrying the last position the finger had.
#[derive(Copy, Clone, Default, Debug, PartialEq)]
pub struct TouchSlot {
    pub occupied: bool,
    pub held: bool,
    pub pressed: bool,
    pub released: bool,
    pub x: f32,
    pub y: f32,
}

/// Stateful finger-to-slot assignment, updated once per frame. Pure state
/// machine; the session owns one and feeds it inside `InputState::sample`.
#[derive(Clone, Debug)]
pub struct FingerTracker {
    /// `fingers[i]` is the finger currently owning 1-based slot `i + 1`.
    /// `None` = free. A freed slot keeps its finger around for one frame
    /// (`freeing`) so the release frame can report the last position.
    fingers: [Option<Finger>; MAX_TOUCHES],
}

#[derive(Copy, Clone, Debug)]
struct Finger {
    id: i32,
    /// Window-space position, updated every frame the finger is seen.
    x: f32,
    y: f32,
    /// Released this frame (or later): the slot frees next frame unless the
    /// same id returns first and re-presses in place.
    freeing: bool,
}

impl FingerTracker {
    pub fn new() -> Self {
        Self {
            fingers: std::array::from_fn(|_| None),
        }
    }

    /// Rolls one frame of raw touch points into the slot table and returns
    /// the per-slot snapshot for that frame, ready for the input snapshot.
    pub fn update(&mut self, raw: &[RawTouch]) -> [TouchSlot; MAX_TOUCHES] {
        let mut out = [TouchSlot::default(); MAX_TOUCHES];

        // Existing slots: match by finger id, never by raw array position.
        for (i, out_slot) in out.iter_mut().enumerate() {
            let Some(f) = self.fingers[i].as_mut() else {
                continue;
            };
            match raw.iter().find(|p| p.id == f.id) {
                Some(p) => {
                    // Still down — or the same id came back during the free
                    // limbo, which re-presses the same slot.
                    f.x = p.x;
                    f.y = p.y;
                    let repressed = f.freeing;
                    f.freeing = false;
                    *out_slot = TouchSlot {
                        occupied: true,
                        held: true,
                        pressed: repressed,
                        released: false,
                        x: p.x,
                        y: p.y,
                    };
                }
                None if f.freeing => {
                    // Released last frame and still gone this frame: the
                    // slot reports nothing; the free pass below clears it.
                }
                None => {
                    // Lifted this frame: report released with the last
                    // position we saw; the slot frees next frame.
                    f.freeing = true;
                    *out_slot = TouchSlot {
                        occupied: true,
                        held: false,
                        pressed: false,
                        released: true,
                        x: f.x,
                        y: f.y,
                    };
                }
            }
        }

        // Free slots whose finger stayed gone through the frame after its
        // release. (The release frame itself kept the slot occupied.)
        self.fingers.iter_mut().for_each(|slot| {
            if let Some(f) = slot
                && f.freeing
                && raw.iter().all(|p| p.id != f.id)
            {
                *slot = None;
            }
        });

        // New ids take the lowest free slot. When every slot is taken, the
        // extra fingers are ignored until a slot frees.
        for p in raw {
            if self
                .fingers
                .iter()
                .any(|f| matches!(f, Some(f) if f.id == p.id))
            {
                continue;
            }
            let free = (0..MAX_TOUCHES).find(|&i| self.fingers[i].is_none());
            if let Some(i) = free {
                self.fingers[i] = Some(Finger {
                    id: p.id,
                    x: p.x,
                    y: p.y,
                    freeing: false,
                });
                out[i] = TouchSlot {
                    occupied: true,
                    held: true,
                    pressed: true,
                    released: false,
                    x: p.x,
                    y: p.y,
                };
            }
        }

        out
    }
}

impl Default for FingerTracker {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::{FingerTracker, MAX_TOUCHES, RawTouch, TouchSlot};

    fn pts(ids: &[(i32, f32, f32)]) -> Vec<RawTouch> {
        ids.iter()
            .map(|&(id, x, y)| RawTouch { id, x, y })
            .collect()
    }

    #[test]
    fn first_finger_takes_slot_one() {
        let mut t = FingerTracker::new();
        let out = t.update(&pts(&[(7, 100.0, 50.0)]));
        assert!(out[0].occupied && out[0].held && out[0].pressed && !out[0].released);
        assert_eq!((out[0].x, out[0].y), (100.0, 50.0));
        for slot in &out[1..] {
            assert!(!slot.occupied);
        }
    }

    #[test]
    fn new_fingers_take_lowest_free_slots() {
        let mut t = FingerTracker::new();
        let _ = t.update(&pts(&[(10, 1.0, 1.0)]));
        let out = t.update(&pts(&[(10, 2.0, 2.0), (20, 3.0, 3.0)]));
        assert!(out[1].occupied && out[1].pressed, "second finger -> slot 2");
        assert_eq!((out[1].x, out[1].y), (3.0, 3.0));
    }

    /// The reported bug: raylib's raw slots renumber when a finger lifts
    /// (the Android backend compacts its arrays), so a game tracking
    /// "touch 1" used to suddenly read a different finger. Slots must not
    /// move: the surviving finger keeps its index and position.
    #[test]
    fn surviving_finger_keeps_its_slot_when_another_lifts() {
        let mut t = FingerTracker::new();
        let _ = t.update(&pts(&[(7, 100.0, 50.0), (3, 200.0, 80.0)]));
        let _ = t.update(&pts(&[(7, 110.0, 60.0), (3, 210.0, 90.0)]));

        // Finger 7 lifts; finger 3 must stay in its own slot, untouched.
        let out = t.update(&pts(&[(3, 220.0, 100.0)]));
        assert!(out[0].released, "slot 1 saw finger 7 lift");
        assert!(out[1].held && !out[1].pressed, "slot 2 still finger 3");
        assert_eq!((out[1].x, out[1].y), (220.0, 100.0));

        let out = t.update(&pts(&[(3, 230.0, 110.0)]));
        assert!(!out[0].occupied, "slot freed the frame after its release");
        assert!(out[1].held && !out[1].pressed);
    }

    #[test]
    fn release_frame_reports_last_position() {
        let mut t = FingerTracker::new();
        let _ = t.update(&pts(&[(5, 40.0, 60.0)]));
        let _ = t.update(&pts(&[(5, 90.0, 70.0)]));
        let out = t.update(&[]);
        assert!(out[0].occupied && out[0].released && !out[0].held && !out[0].pressed);
        assert_eq!(
            (out[0].x, out[0].y),
            (90.0, 70.0),
            "last position, not zero"
        );
    }

    #[test]
    fn slot_frees_the_frame_after_release() {
        let mut t = FingerTracker::new();
        let _ = t.update(&pts(&[(5, 40.0, 60.0)]));
        let _ = t.update(&pts(&[(5, 90.0, 70.0)]));
        let _ = t.update(&pts(&[])); // release frame
        let out = t.update(&pts(&[])); // frame after: freed
        assert!(!out[0].occupied);

        // A brand-new finger can now claim the freed slot.
        let out = t.update(&pts(&[(99, 1.0, 1.0)]));
        assert!(out[0].occupied && out[0].pressed);
    }

    #[test]
    fn reused_id_represses_the_same_slot() {
        let mut t = FingerTracker::new();
        let _ = t.update(&pts(&[(5, 40.0, 60.0)]));
        let release = t.update(&pts(&[]));
        assert!(release[0].released);
        // Platform reuses the id for a fresh tap while the slot is still
        // freeing: same slot, fresh press.
        let out = t.update(&pts(&[(5, 12.0, 34.0)]));
        assert!(out[0].occupied && out[0].held && out[0].pressed && !out[0].released);
        assert_eq!((out[0].x, out[0].y), (12.0, 34.0));
        // And it keeps holding afterwards without re-pressing.
        let out = t.update(&pts(&[(5, 12.0, 34.0)]));
        assert!(out[0].held && !out[0].pressed);
    }

    #[test]
    fn freed_slot_refills_from_the_lowest_index() {
        let mut t = FingerTracker::new();
        let _ = t.update(&pts(&[(1, 0.0, 0.0), (2, 0.0, 0.0)]));
        let _ = t.update(&pts(&[(1, 0.0, 0.0), (2, 0.0, 0.0)]));
        let _ = t.update(&pts(&[(2, 0.0, 0.0)])); // finger 1 lifts
        let _ = t.update(&pts(&[(2, 0.0, 0.0)])); // slot 1 freed
        let out = t.update(&pts(&[(2, 0.0, 0.0), (3, 0.0, 0.0)]));
        assert!(out[0].pressed, "finger 3 claimed the lowest free slot");
        assert!(out[1].held && !out[1].pressed, "finger 2 undisturbed");
    }

    #[test]
    fn overflow_ids_are_ignored_until_a_slot_frees() {
        let mut t = FingerTracker::new();
        let ids: Vec<(i32, f32, f32)> = (1..=MAX_TOUCHES as i32 + 1)
            .map(|n| (n, n as f32, 0.0))
            .collect();
        let out = t.update(&pts(&ids));
        for slot in out.iter().take(MAX_TOUCHES) {
            assert!(slot.occupied && slot.pressed);
        }
        // The 9th id has nowhere to go; nothing crashes.
        let out = t.update(&pts(&ids));
        assert!(out.iter().all(|s| s.occupied && s.held && !s.pressed));
    }

    #[test]
    fn empty_frames_report_nothing() {
        let mut t = FingerTracker::new();
        let out = t.update(&[]);
        assert!(out.iter().all(|s| !s.occupied));
        let out = t.update(&[]);
        assert!(out.iter().all(|s| !s.occupied));
    }

    #[test]
    fn duplicate_raw_ids_do_not_double_place() {
        let mut t = FingerTracker::new();
        let out = t.update(&pts(&[(9, 1.0, 1.0), (9, 2.0, 2.0)]));
        assert_eq!(
            out.iter().filter(|s| s.occupied).count(),
            1,
            "one id, one slot"
        );
        assert!(out[0].held && out[0].pressed);
    }

    /// Default slot shape: `TouchSlot::default()` reads as an empty slot.
    #[test]
    fn default_slot_is_empty() {
        assert_eq!(
            TouchSlot::default(),
            TouchSlot {
                occupied: false,
                held: false,
                pressed: false,
                released: false,
                x: 0.0,
                y: 0.0,
            }
        );
    }
}
