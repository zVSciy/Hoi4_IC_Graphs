//! Reading the game's memory without ever crashing on a bad pointer.

use std::{ffi::c_void, mem::MaybeUninit};

use windows_sys::Win32::System::{
    Diagnostics::Debug::ReadProcessMemory, Threading::GetCurrentProcess,
};

/// Types for which every bit pattern is a valid value.
///
/// # Safety
/// Implementors must be plain data without padding or invalid values.
pub unsafe trait Plain: Copy {}
// SAFETY: integers have no padding and no invalid values.
unsafe impl Plain for u8 {}
// SAFETY: as above.
unsafe impl Plain for i32 {}
// SAFETY: as above.
unsafe impl Plain for u64 {}
// SAFETY: as above.
unsafe impl Plain for i64 {}
// SAFETY: an array of plain data is plain data.
unsafe impl<T: Plain, const N: usize> Plain for [T; N] {}

fn copy(address: usize, target: *mut c_void, len: usize) -> bool {
    let mut copied = 0;
    // SAFETY: `target` is valid for `len` bytes (guaranteed by the callers
    // below). A bad source address makes the call fail instead of faulting.
    let ok = unsafe {
        ReadProcessMemory(
            GetCurrentProcess(),
            address as *const c_void,
            target,
            len,
            &mut copied,
        )
    };
    ok != 0 && copied == len
}

/// The value at `address`, or `None` if that is not readable memory.
pub fn read<T: Plain>(address: usize) -> Option<T> {
    let mut value = MaybeUninit::<T>::uninit();
    // SAFETY: on success every byte was written, and any bytes are a valid T.
    copy(address, value.as_mut_ptr().cast(), size_of::<T>()).then(|| unsafe { value.assume_init() })
}

/// `count` values starting at `address`.
pub fn read_many<T: Plain>(address: usize, count: usize) -> Option<Vec<T>> {
    let mut values: Vec<T> = Vec::with_capacity(count);
    let ok = copy(
        address,
        values.as_mut_ptr().cast(),
        count.checked_mul(size_of::<T>())?,
    );
    // SAFETY: on success all `count` elements were written.
    ok.then(|| unsafe { values.set_len(count) })?;
    Some(values)
}
