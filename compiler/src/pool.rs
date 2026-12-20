//! Memory for the many small pieces that the compiler needs. The allocator of Windows takes a quarter of the
//! compiler's time, so each thread keeps what it frees, by size, and takes it again without asking.

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicU32, Ordering};

pub struct Pool;

/// Pieces up to 1024 bytes, in steps of 16.
const STEP: usize = 16;
const SIZES: usize = 64;
/// How much to ask Windows for at once.
const CHUNK: usize = 1 << 20;

#[repr(C)]
struct Own {
    /// Free pieces of each size. Each starts with the address of the next.
    free: [*mut u8; SIZES],
    /// What is left of the last chunk.
    at: *mut u8,
    left: usize,
}

#[link(name = "kernel32")]
extern "system" {
    fn TlsAlloc() -> u32;
    fn TlsGetValue(key: u32) -> *mut Own;
    fn TlsSetValue(key: u32, value: *mut Own) -> i32;
    fn TlsFree(key: u32) -> i32;
}

const NONE: u32 = u32::MAX;
static KEY: AtomicU32 = AtomicU32::new(NONE);

/// What belongs to this thread. `thread_local!` is slow with the GNU tools, and uses memory itself.
#[inline]
unsafe fn own() -> *mut Own {
    let key = KEY.load(Ordering::Relaxed);
    if key != NONE {
        let own = TlsGetValue(key);
        if !own.is_null() {
            return own;
        }
    }
    first()
}

#[cold]
unsafe fn first() -> *mut Own {
    let mut key = KEY.load(Ordering::Relaxed);
    if key == NONE {
        let new = TlsAlloc();
        match KEY.compare_exchange(NONE, new, Ordering::Relaxed, Ordering::Relaxed) {
            Ok(_) => key = new,
            Err(other) => {
                TlsFree(new);
                key = other;
            }
        }
    }
    let own = System.alloc_zeroed(Layout::new::<Own>()) as *mut Own;
    if !own.is_null() {
        TlsSetValue(key, own);
    }
    own
}

/// Which size a piece has here, if it is small.
#[inline]
fn size(l: &Layout) -> Option<usize> {
    (l.size() <= SIZES * STEP && l.align() <= STEP && l.size() > 0).then(|| (l.size() - 1) / STEP)
}

unsafe impl GlobalAlloc for Pool {
    #[inline]
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        let Some(size) = size(&l) else { return System.alloc(l) };
        let own = own();
        if own.is_null() {
            return own.cast();
        }
        let piece = (*own).free[size];
        if !piece.is_null() {
            (*own).free[size] = *piece.cast::<*mut u8>();
            return piece;
        }
        let bytes = (size + 1) * STEP;
        if (*own).left < bytes {
            // What was left is lost: less than one piece.
            (*own).at = System.alloc(Layout::from_size_align_unchecked(CHUNK, STEP));
            (*own).left = if (*own).at.is_null() { 0 } else { CHUNK };
            if (*own).left == 0 {
                return std::ptr::null_mut();
            }
        }
        let piece = (*own).at;
        (*own).at = piece.add(bytes);
        (*own).left -= bytes;
        piece
    }

    /// A piece stays with the thread that frees it, whichever asked for it.
    #[inline]
    unsafe fn dealloc(&self, piece: *mut u8, l: Layout) {
        let Some(size) = size(&l) else { return System.dealloc(piece, l) };
        let own = own();
        if !own.is_null() {
            *piece.cast::<*mut u8>() = (*own).free[size];
            (*own).free[size] = piece;
        }
    }

    unsafe fn realloc(&self, piece: *mut u8, l: Layout, bytes: usize) -> *mut u8 {
        let new = Layout::from_size_align_unchecked(bytes, l.align());
        match (size(&l), size(&new)) {
            (None, None) => return System.realloc(piece, l, bytes),
            (a, b) if a == b => return piece,
            _ => {}
        }
        let to = self.alloc(new);
        if !to.is_null() {
            std::ptr::copy_nonoverlapping(piece, to, l.size().min(bytes));
            self.dealloc(piece, l);
        }
        to
    }
}
