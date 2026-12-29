//! The caretaker lock (03 §10).
use crate::error::{Error, Kind, Result};
use std::fs::{File, OpenOptions, TryLockError};
use std::path::Path;

/// A file whose OS lock, when it has one, is given up by an explicit unlock when this is dropped. Closing alone
/// leaves the lock with any copy of the open file, and a child process that another thread is starting holds one
/// until its program begins (03 §10).
pub struct Held(pub File);

impl Drop for Held {
    fn drop(&mut self) {
        let _ = self.0.unlock();
    }
}

/// One writer at a time of something that is read, changed and written back (03 §8, 10 §6, 22 §1): `name` in the
/// state folder, waited for and given up on drop.
pub fn turn(state_dir: &Path, name: &str) -> Result<Held> {
    let path = state_dir.join(name);
    let held = Held(OpenOptions::new().read(true).append(true).create(true).open(&path).map_err(|e| Error::io(&e, &path))?);
    crate::faults::at("turn");
    held.0.lock().map_err(|e| Error::io(&e, &path))?;
    Ok(held)
}

/// Held while alive; dropping unlocks the file and closes it.
pub struct CaretakerLock(#[allow(dead_code)] Held);

pub fn acquire(state_dir: &Path) -> Result<CaretakerLock> {
    let path = state_dir.join("caretaker.lock");
    let f = Held(OpenOptions::new().read(true).append(true).create(true).open(&path).map_err(|e| Error::io(&e, &path))?);
    match f.0.try_lock() {
        Ok(()) => Ok(CaretakerLock(f)),
        Err(TryLockError::WouldBlock) => Err(Error::new(
            Kind::LockBusy,
            format!(
                "this vault is being written by another maintenance run (Librarian, indexer, organizer or consolidation); retry once it has finished ({})",
                std::path::absolute(&path).unwrap_or(path).display()
            ),
        )),
        Err(TryLockError::Error(e)) => Err(Error::io(&e, &path)),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn lk_06_a_copy_of_the_open_file_does_not_keep_the_lock() {
        let d = tempfile::tempdir().unwrap();
        let held = super::acquire(d.path()).unwrap();
        // what a child process being started holds for a moment: the same open file
        let _copy = held.0.0.try_clone().unwrap();
        drop(held);
        super::acquire(d.path()).unwrap();
    }
}
