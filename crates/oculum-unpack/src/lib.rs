//! Unpacks the Brotli copy of the program, for browsers whose `DecompressionStream` cannot. The
//! copy is a quarter smaller than gzip. Runs in `apps/web/program.js`, piece by piece, while the
//! download goes on.
use brotli_decompressor::{BrotliDecompressStream, BrotliResult, BrotliState, StandardAlloc};
use std::cell::RefCell;

/// Bytes taken and given at once.
pub const PIECE: usize = 1 << 18;

pub struct Unpacker {
    state: BrotliState<StandardAlloc, StandardAlloc, StandardAlloc>,
    input: Vec<u8>,
    output: Vec<u8>,
    /// The part of `input` still to be read.
    rest: std::ops::Range<usize>,
    done: bool,
}
impl Default for Unpacker {
    fn default() -> Self {
        let alloc = StandardAlloc::default;
        Self { state: BrotliState::new(alloc(), alloc(), alloc()), input: vec![0; PIECE], output: vec![0; PIECE], rest: 0..0, done: false }
    }
}
impl Unpacker {
    /// The next piece of the file, of at most [`PIECE`] bytes. Take all output first.
    pub fn give(&mut self, bytes: &[u8]) {
        self.input[..bytes.len()].copy_from_slice(bytes);
        self.rest = 0..bytes.len();
    }
    /// The next piece of the content. Empty: it needs more input, or is done. `None`: not Brotli.
    pub fn take(&mut self) -> Option<&[u8]> {
        if self.done {
            return Some(&[]);
        }
        let (mut left, mut at, mut room, mut out, mut total) = (self.rest.len(), self.rest.start, PIECE, 0, 0);
        let result = BrotliDecompressStream(&mut left, &mut at, &self.input, &mut room, &mut out, &mut self.output, &mut total, &mut self.state);
        self.rest = at..at + left;
        match result {
            BrotliResult::ResultFailure => return None,
            BrotliResult::ResultSuccess => self.done = true,
            _ => {}
        }
        Some(&self.output[..out])
    }
    pub fn done(&self) -> bool {
        self.done
    }
}

thread_local! {
    static UNPACKER: RefCell<Unpacker> = RefCell::default();
}

/// Where to write the next piece.
#[unsafe(no_mangle)]
pub extern "C" fn input() -> *mut u8 {
    UNPACKER.with_borrow_mut(|u| u.input.as_mut_ptr())
}
/// `length` bytes were written there.
#[unsafe(no_mangle)]
pub extern "C" fn give(length: usize) {
    UNPACKER.with_borrow_mut(|u| u.rest = 0..length.min(PIECE));
}
/// Unpacks into [`output`]: the number of bytes there, or -1 for a broken file.
#[unsafe(no_mangle)]
pub extern "C" fn take() -> i32 {
    UNPACKER.with_borrow_mut(|u| u.take().map_or(-1, |b| b.len() as i32))
}
#[unsafe(no_mangle)]
pub extern "C" fn output() -> *const u8 {
    UNPACKER.with_borrow(|u| u.output.as_ptr())
}
#[unsafe(no_mangle)]
pub extern "C" fn done() -> bool {
    UNPACKER.with_borrow(Unpacker::done)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// "hello hello hello hello\n" as a Brotli file.
    const FILE: &[u8] = include_bytes!("../tests/hello.br");

    fn unpack(file: &[u8], piece: usize) -> Option<(Vec<u8>, bool)> {
        let (mut u, mut out) = (Unpacker::default(), vec![]);
        for part in file.chunks(piece) {
            u.give(part);
            loop {
                let got = u.take()?;
                if got.is_empty() {
                    break;
                }
                out.extend(got);
            }
        }
        Some((out, u.done()))
    }

    #[test]
    fn pieces_of_any_size_give_the_same_content() {
        for piece in [1, 5, 1000] {
            assert_eq!(unpack(FILE, piece), Some((b"hello hello hello hello\n".repeat(20_000), true)), "{piece}");
        }
    }
    #[test]
    fn a_cut_file_is_not_done_and_a_broken_one_fails() {
        assert!(!unpack(&FILE[..FILE.len() - 1], 7).is_some_and(|(_, done)| done));
        assert_eq!(unpack(&[0xff; 64], 64), None);
    }
}
