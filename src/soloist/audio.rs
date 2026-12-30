//! The level Soloist plays at, remembered for its next start.
use std::sync::{
    Arc,
    atomic::{AtomicU8, Ordering},
};

/// No level yet: Soloist has not played.
const NO_LEVEL: u8 = u8::MAX;

/// The listening level to bring back when Soloist's player restarts. Clones
/// share one level across the interface and child restarts.
#[derive(Clone)]
pub struct OutputVolume(Arc<AtomicU8>);
impl Default for OutputVolume {
    fn default() -> Self {
        Self(Arc::new(AtomicU8::new(NO_LEVEL)))
    }
}
impl OutputVolume {
    /// What Soloist's player should come back at, once it has played at all.
    pub fn remembered(&self) -> Option<u8> {
        let percent = self.0.load(Ordering::Relaxed);
        (percent != NO_LEVEL).then_some(percent)
    }
    /// Returns whether that changed, so the session can be saved.
    pub fn remember(&self, percent: u8) -> bool {
        let percent = percent.min(100);
        self.0.swap(percent, Ordering::Relaxed) != percent
    }
}
