//! Free space on the drives the projects live on. Read-only.

use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq)]
pub struct Drive {
    pub letter: char,
    pub free: u64,
    pub total: u64,
}

/// the user's rule: keep 20 GB free.
pub const KEEP_FREE: u64 = 20 << 30;

impl Drive {
    pub fn is_low(&self) -> bool {
        self.free < KEEP_FREE
    }
    pub fn free_text(&self) -> String {
        format!("{}: {} GB free", self.letter, self.free >> 30)
    }
}

/// C: and every drive a project folder is on.
pub fn read(paths: impl Iterator<Item = PathBuf>) -> Vec<Drive> {
    let mut letters: Vec<char> = paths
        .filter_map(|p| {
            let s = p.to_string_lossy();
            let mut c = s.chars();
            let l = c.next()?.to_ascii_uppercase();
            (l.is_ascii_alphabetic() && c.next() == Some(':')).then_some(l)
        })
        .collect();
    letters.push('C');
    letters.sort_unstable();
    letters.dedup();
    letters.into_iter().filter_map(space).collect()
}

#[cfg(windows)]
fn space(letter: char) -> Option<Drive> {
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    let root: Vec<u16> = format!("{letter}:\\\0").encode_utf16().collect();
    let (mut free, mut total) = (0u64, 0u64);
    // SAFETY: a NUL-terminated string and two valid out pointers; the last may be null.
    let ok =
        unsafe { GetDiskFreeSpaceExW(root.as_ptr(), &mut free, &mut total, std::ptr::null_mut()) };
    (ok != 0 && total > 0).then_some(Drive {
        letter,
        free,
        total,
    })
}

#[cfg(not(windows))]
fn space(_: char) -> Option<Drive> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn low_space_and_text() {
        let d = |gb: u64| Drive {
            letter: 'D',
            free: gb << 30,
            total: 1 << 40,
        };
        assert!(d(19).is_low() && !d(20).is_low());
        assert_eq!(d(129).free_text(), "D: 129 GB free");
        let real = read([PathBuf::from("rel"), PathBuf::from(r"\\nas\x")].into_iter());
        assert!(real.len() <= 1);
    }
}
