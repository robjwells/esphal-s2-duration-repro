//! Buffer of the `defmt` logger.

/// The size of the buffer.
const BUFFERSIZE: usize = 64;

pub struct LogBuffer {
    /// Current state of the buffer.
    state: BufferState,

    /// Current cursor into the buffer.
    pub cursor: usize,

    /// Buffered data.
    pub data: [u8; BUFFERSIZE],
}

impl LogBuffer {
    /// Static initializer.
    #[allow(clippy::new_without_default)]
    pub const fn new() -> Self {
        Self {
            state: BufferState::Active,
            cursor: 0,
            data: [0u8; BUFFERSIZE],
        }
    }

    /// Marks the buffer to be flushed.
    #[inline]
    pub fn flush(&mut self) {
        self.state = BufferState::Flush
    }

    /// Resets the buffer.
    pub fn reset(&mut self) {
        self.state = BufferState::Active;
        self.cursor = 0;
    }

    /// Writes to the buffer.
    pub fn write(&mut self, bytes: &[u8]) {
        // If not active, return immediately.
        if self.flushing() {
            return;
        }

        // Get the minimum size.
        let n = core::cmp::min(BUFFERSIZE - self.cursor, bytes.len());

        // Write the bytes.
        #[allow(clippy::needless_range_loop)]
        for i in 0..n {
            self.data[self.cursor + i] = bytes[i];
        }

        // Increment the cursor.
        self.cursor += n;

        // If limit reached, set as flush.
        if self.cursor >= (BUFFERSIZE - 2) {
            self.state = BufferState::Flush;
        }
    }

    /// Returns `true` if the given number of bytes can be written to the buffer.
    #[inline]
    pub(super) fn accepts(&self, n: usize) -> bool {
        ((self.cursor + n) < BUFFERSIZE) & self.writable()
    }

    /// Returns `true` if the buffer can be written to.
    #[inline]
    pub(super) fn writable(&self) -> bool {
        self.state == BufferState::Active
    }

    /// Returns `true` if the buffer is being flushed.
    #[inline]
    pub fn flushing(&self) -> bool {
        self.state == BufferState::Flush
    }
}

/// The current state of the buffer.
#[derive(Clone, Copy, Eq, PartialEq)]
enum BufferState {
    /// This buffer can be written to.
    Active = 0,

    /// This buffer is full and must be flushed.
    Flush = 1,
}
