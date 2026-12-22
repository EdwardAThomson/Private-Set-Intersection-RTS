//! Files shared by the desktop game and split-play. A directory holds at most one match.

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::Path;

use crate::audit::{Reveal, Shown, Transcript};

/// Check before playing, so a player can choose another directory while there is still time.
pub fn check(directory: &Path) -> io::Result<()> {
    for name in ["transcript.bin", "reveal0.bin", "reveal1.bin", "shown0.bin", "shown1.bin"] {
        match directory.join(name).symlink_metadata() {
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
            Ok(_) => {
                return Err(io::Error::new(
                    io::ErrorKind::AlreadyExists,
                    format!("{name} already exists. Choose a fresh save directory"),
                ))
            }
        }
    }
    Ok(())
}

/// Check again at save time. All writers claim the same file first, even when saving different seats.
/// Fill the transcript last for concurrent readers. This does not guarantee write order after power loss.
pub fn write(
    directory: &Path,
    transcript: &Transcript,
    reveals: &[Option<Reveal>; 2],
    shown: &[Shown],
) -> io::Result<()> {
    fs::create_dir_all(directory)?;
    check(directory)?;
    let mut created = Vec::new();
    let mut create = |name: &str| {
        let path = directory.join(name);
        let file = File::create_new(&path)?;
        created.push(path);
        Ok::<_, io::Error>(file)
    };
    let result = (|| {
        let mut record = create("transcript.bin")?;
        for (player, reveal) in reveals.iter().enumerate() {
            if let Some(reveal) = reveal {
                create(&format!("reveal{player}.bin"))?.write_all(&reveal.encode())?;
            }
        }
        for signed in shown {
            create(&format!("shown{}.bin", signed.player))?.write_all(&signed.encode())?;
        }
        record.write_all(&transcript.encode())
    })();
    if result.is_err() {
        // Drop all handles first. Release the exclusive transcript reservation last.
        for path in created.iter().rev() {
            if let Err(error) = fs::remove_file(path) {
                eprintln!("could not clean up {}: {error}", path.display());
            }
        }
    }
    result
}
