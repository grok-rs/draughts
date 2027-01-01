//! Files in memory. They stay there until the program ends, so all of it can point to them.

use std::fs::File;
use std::io;
use std::path::Path;

/// How the tables get into memory.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Memory {
    /// Mapped: several programs share them, and a page is fetched when it is first read.
    Shared,
    /// Mapped, and every page fetched at once: a few seconds at the start, and none of the small waits later.
    Ready,
    /// A copy of our own in huge pages, which saves the processor most of its walks through the page tables. Two programs need twice the room.
    Huge,
}

#[cfg(unix)]
unsafe extern "C" {
    fn mmap(at: *mut core::ffi::c_void, len: usize, prot: i32, flags: i32, fd: i32, offset: i64) -> *mut core::ffi::c_void;
    #[cfg(target_os = "linux")]
    fn madvise(at: *mut core::ffi::c_void, len: usize, advice: i32) -> i32;
}

#[cfg(unix)]
pub fn mapped(path: &Path, ready: bool) -> io::Result<&'static [u8]> {
    use std::os::fd::AsRawFd;
    let file = File::open(path)?;
    let len = file.metadata()?.len() as usize;
    if len == 0 {
        return Err(io::ErrorKind::UnexpectedEof.into());
    }
    let populate = if ready && cfg!(target_os = "linux") { 0x8000 } else { 0 };
    // SAFETY: a fresh read-only (1), shared (1) mapping of an open file.
    let start = unsafe { mmap(core::ptr::null_mut(), len, 1, 1 | populate, file.as_raw_fd(), 0) };
    if start.addr() == usize::MAX {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: readable, `len` bytes long, and never unmapped. Nobody writes to the tables while they are read.
    Ok(unsafe { core::slice::from_raw_parts(start.cast(), len) })
}

#[cfg(not(unix))]
pub fn mapped(path: &Path, _ready: bool) -> io::Result<&'static [u8]> {
    Ok(std::fs::read(path)?.leak())
}

/// The files one after the other in one stretch of memory with huge pages, read by several threads.
pub fn copied(paths: &[std::path::PathBuf], threads: usize) -> io::Result<Vec<&'static [u8]>> {
    let sizes = paths.iter().map(|p| Ok(std::fs::metadata(p)?.len() as usize)).collect::<io::Result<Vec<_>>>()?;
    let mut rest = room(sizes.iter().map(|s| s.next_multiple_of(64)).sum())?;
    let mut parts = Vec::new();
    for (path, &size) in paths.iter().zip(&sizes) {
        let (part, behind) = rest.split_at_mut(size.next_multiple_of(64));
        parts.push((path, &mut part[..size]));
        rest = behind;
    }
    let starts: Vec<(*const u8, usize)> = parts.iter().map(|(_, part)| (part.as_ptr(), part.len())).collect();
    // The large ones first, in pieces, so that all threads end together.
    const PIECE: usize = 32 << 20;
    let pieces: Vec<_> = parts
        .into_iter()
        .flat_map(|(path, part)| part.chunks_mut(PIECE).enumerate().map(move |(i, to)| (path, i * PIECE, to)))
        .collect();
    let work = std::sync::Mutex::new(pieces.into_iter());
    std::thread::scope(|scope| {
        let readers: Vec<_> = (0..threads.max(1))
            .map(|_| {
                scope.spawn(|| -> io::Result<()> {
                    loop {
                        let next = work.lock().unwrap().next();
                        let Some((path, from, to)) = next else { return Ok(()) };
                        let mut file = File::open(path)?;
                        io::Seek::seek(&mut file, io::SeekFrom::Start(from as u64))?;
                        io::Read::read_exact(&mut file, to)?;
                    }
                })
            })
            .collect();
        readers.into_iter().try_for_each(|r| r.join().unwrap())
    })?;
    // SAFETY: parts of a stretch that lives for ever, and nobody writes to it any more.
    Ok(starts.into_iter().map(|(at, len)| unsafe { core::slice::from_raw_parts(at, len) }).collect())
}

#[cfg(target_os = "linux")]
fn room(len: usize) -> io::Result<&'static mut [u8]> {
    const HUGE: usize = 2 << 20;
    // SAFETY: fresh memory of our own (private, anonymous), readable and writable.
    let start = unsafe { mmap(core::ptr::null_mut(), len + HUGE, 3, 0x22, -1, 0) };
    if start.addr() == usize::MAX {
        return Err(io::Error::last_os_error());
    }
    let start = start.wrapping_byte_add(start.addr().next_multiple_of(HUGE) - start.addr());
    // SAFETY: within the mapping; 14 asks for huge pages, and a system without them refuses, which does no harm.
    unsafe { madvise(start, len, 14) };
    // SAFETY: `len` bytes from here on are inside the mapping, all zero, and nobody else knows them.
    Ok(unsafe { core::slice::from_raw_parts_mut(start.cast(), len) })
}

#[cfg(not(target_os = "linux"))]
fn room(len: usize) -> io::Result<&'static mut [u8]> {
    Ok(vec![0; len].leak())
}
