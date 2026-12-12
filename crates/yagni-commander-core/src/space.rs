//! Free space on the filesystem holding a folder, for the panel footer. It
//! comes with each directory read ([`crate::Listing::free_space`]), off the UI
//! thread: on a dead network mount the call hangs like the read itself.

use std::path::Path;

/// The free bytes on the filesystem holding the local folder `dir`: what
/// the user can still write, without the blocks reserved for root (`df`'s
/// "Avail"). `None` if it can't be asked, or has no size of its own
/// (`/proc`).
pub fn free_space(dir: &Path) -> Option<u64> {
    let (block, total, free) = blocks(dir)?;
    free_bytes(block, total, free)
}

fn free_bytes(block: u64, total: u64, free: u64) -> Option<u64> {
    (total > 0).then(|| free.saturating_mul(block))
}

/// Block size, blocks and blocks available to the user.
#[cfg(not(target_os = "macos"))]
fn blocks(dir: &Path) -> Option<(u64, u64, u64)> {
    let stat = nix::sys::statvfs::statvfs(dir).ok()?;
    Some((stat.fragment_size(), stat.blocks(), stat.blocks_available()))
}

/// Not `statvfs`: its block counts are 32 bits on macOS, too few for a
/// volume over 16 TiB (a NAS).
#[cfg(target_os = "macos")]
fn blocks(dir: &Path) -> Option<(u64, u64, u64)> {
    let stat = nix::sys::statfs::statfs(dir).ok()?;
    Some((
        u64::from(stat.block_size()),
        stat.blocks(),
        stat.blocks_available(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `df` is the reference. The total, since the free space changes while
    /// the tests run: it checks the block size too.
    #[test]
    fn the_size_is_the_one_df_shows() {
        let tmp = tempfile::tempdir().unwrap();
        let out = std::process::Command::new("df")
            .arg("-Pk")
            .arg(tmp.path())
            .output()
            .unwrap();
        let text = String::from_utf8(out.stdout).unwrap();
        let kib: u64 = text
            .lines()
            .nth(1)
            .and_then(|line| line.split_whitespace().nth(1))
            .and_then(|kib| kib.parse().ok())
            .unwrap();
        let (block, total, _) = blocks(tmp.path()).unwrap();
        // df rounds to whole KiB.
        assert!((block * total).abs_diff(kib * 1024) < 1024);
        assert!(free_space(tmp.path()).unwrap() <= block * total);
    }

    #[test]
    fn a_missing_folder_has_none() {
        let tmp = tempfile::tempdir().unwrap();
        assert_eq!(free_space(&tmp.path().join("gone")), None);
    }

    #[test]
    fn a_filesystem_without_a_size_has_none() {
        assert_eq!(free_bytes(4096, 0, 0), None);
        #[cfg(target_os = "linux")]
        assert_eq!(free_space(Path::new("/proc")), None);
    }

    #[test]
    fn a_full_disk_has_no_free_bytes_and_absurd_sizes_do_not_overflow() {
        assert_eq!(free_bytes(4096, 10, 0), Some(0));
        assert_eq!(free_bytes(4096, 10, 2), Some(8192));
        assert_eq!(free_bytes(4096, u64::MAX, u64::MAX), Some(u64::MAX));
    }
}
