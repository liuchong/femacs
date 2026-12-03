//! Bounded SPSC-friendly input and IME event ring buffer (`C01`).

#![forbid(unsafe_code)]

use std::collections::VecDeque;
use std::sync::{Mutex, OnceLock};

#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InputEventKind {
    KeyDown = 1,
    KeyUp = 2,
    ImePreedit = 3,
    ImeCommit = 4,
    MouseMove = 5,
    MouseButton = 6,
    Scroll = 7,
    Magnify = 8,
    Resize = 9,
    AppearanceChanged = 10,
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct InputEvent {
    pub kind: u32,
    pub flags: u32,
    pub timestamp_ns: u64,
    pub frame_id: u64,
    pub scancode: u32,
    pub keycode: u32,
    pub modifiers: u32,
    pub delta_x: f32,
    pub delta_y: f32,
    pub phase: u32,
    pub utf8_len: u32,
    pub utf8_inline: [u8; 64],
}

impl Default for InputEvent {
    fn default() -> Self {
        Self {
            kind: 0,
            flags: 0,
            timestamp_ns: 0,
            frame_id: 0,
            scancode: 0,
            keycode: 0,
            modifiers: 0,
            delta_x: 0.0,
            delta_y: 0.0,
            phase: 0,
            utf8_len: 0,
            utf8_inline: [0; 64],
        }
    }
}

pub struct InputEventRing {
    capacity: usize,
    queue: Mutex<VecDeque<InputEvent>>,
}

impl InputEventRing {
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            capacity: capacity.max(1),
            queue: Mutex::new(VecDeque::with_capacity(capacity.max(1))),
        }
    }

    /// Push one input event. Returns `false` if oldest element had to be evicted.
    pub fn push(&self, ev: InputEvent) -> bool {
        let Ok(mut q) = self.queue.lock() else {
            return false;
        };
        let mut clean = true;
        if q.len() >= self.capacity {
            q.pop_front();
            clean = false;
        }
        q.push_back(ev);
        clean
    }

    pub fn pop(&self) -> Option<InputEvent> {
        let Ok(mut q) = self.queue.lock() else {
            return None;
        };
        q.pop_front()
    }

    pub fn len(&self) -> usize {
        self.queue.lock().map(|q| q.len()).unwrap_or(0)
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

static GLOBAL_INPUT_RING: OnceLock<InputEventRing> = OnceLock::new();

pub fn global_input_ring() -> &'static InputEventRing {
    GLOBAL_INPUT_RING.get_or_init(|| InputEventRing::with_capacity(4096))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn input_ring_preserves_fifo_and_bounds_capacity() {
        assert_eq!(core::mem::size_of::<InputEvent>(), 120);
        assert_eq!(core::mem::align_of::<InputEvent>(), 8);

        let ring = InputEventRing::with_capacity(3);
        assert!(ring.is_empty());

        for seq in 1..=3u32 {
            assert!(ring.push(InputEvent {
                kind: InputEventKind::KeyDown as u32,
                keycode: seq,
                ..InputEvent::default()
            }));
        }
        assert_eq!(ring.len(), 3);

        // Overflow returns false and evicts oldest (keycode 1).
        assert!(!ring.push(InputEvent {
            kind: InputEventKind::ImeCommit as u32,
            keycode: 4,
            ..InputEvent::default()
        }));
        assert_eq!(ring.len(), 3);

        let popped: Vec<u32> = (0..4).filter_map(|_| ring.pop().map(|e| e.keycode)).collect();
        assert_eq!(popped, vec![2, 3, 4]);
        assert!(ring.is_empty());
    }
}
