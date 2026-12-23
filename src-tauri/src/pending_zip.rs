use std::fs::{self, File, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};

/// Creates `<name><suffix>`, or `<name>_1<suffix>`, `<name>_2<suffix>`, ... when that is taken.
/// The check and the creation are one step, so a file that appears meanwhile is not overwritten.
fn create_unique(dir: &Path, name: &str, suffix: &str) -> io::Result<(PathBuf, File)> {
    let mut counter = 0;
    loop {
        let path = dir.join(match counter {
            0 => format!("{name}{suffix}"),
            n => format!("{name}_{n}{suffix}"),
        });
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(file) => return Ok((path, file)),
            // On Windows a folder with that name is reported as access denied
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists || path.exists() => counter += 1,
            Err(e) => return Err(e),
        }
    }
}

/// A ZIP that is still being written. It is called `<name>.processing.zip` until `complete` renames
/// it to `<name>.zip`, so if the app dies halfway there is no truncated `<name>.zip`.
///
/// Dropped without `complete` (the job failed), it tries to delete the file. Declare it before the
/// writer that holds the `File`, so that the file is closed by then.
#[must_use]
pub struct PendingZip {
    path: PathBuf,
    output_dir: PathBuf,
    name: String,
    completed: bool,
}

impl PendingZip {
    /// An existing `<name>.processing.zip` is another running job's or was left by a crash. The two
    /// look the same, so it is never reused.
    pub fn create(output_dir: &Path, name: &str) -> io::Result<(Self, File)> {
        let (path, file) = create_unique(output_dir, name, ".processing.zip")?;
        let pending = Self {
            path,
            output_dir: output_dir.to_path_buf(),
            name: name.to_string(),
            completed: false,
        };
        Ok((pending, file))
    }

    /// Takes the finished file back to close it before the rename, and returns the final path.
    pub fn complete(mut self, file: File) -> io::Result<PathBuf> {
        drop(file);
        // `rename` replaces whatever has the target name, so reserve the name with an empty file
        // first and replace that. Only a crash between these two calls can leave the empty file, and
        // the finished archive is then still there as `.processing.zip`
        let (output_path, reserved) = create_unique(&self.output_dir, &self.name, ".zip")?;
        drop(reserved);
        if let Err(e) = fs::rename(&self.path, &output_path) {
            let _ = fs::remove_file(&output_path);
            return Err(e);
        }
        self.completed = true;
        Ok(output_path)
    }
}

impl Drop for PendingZip {
    fn drop(&mut self) {
        if !self.completed {
            let _ = fs::remove_file(&self.path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn temp_test_dir(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "arcvault_pending_zip_{label}_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn names(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn has_the_zip_name_only_once_complete() {
        let dir = temp_test_dir("complete");
        let (pending, mut file) = PendingZip::create(&dir, "v1.2").unwrap();
        file.write_all(b"data").unwrap();
        assert_eq!(names(&dir), ["v1.2.processing.zip"]);

        let output = pending.complete(file).unwrap();
        assert_eq!(output, dir.join("v1.2.zip"));
        assert_eq!(names(&dir), ["v1.2.zip"]);
        assert_eq!(fs::read(&output).unwrap(), b"data");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_failed_job_leaves_nothing_behind() {
        let dir = temp_test_dir("failed");
        let (pending, file) = PendingZip::create(&dir, "a").unwrap();
        drop(file);
        drop(pending);
        assert!(names(&dir).is_empty());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_failed_rename_leaves_no_empty_zip() {
        let dir = temp_test_dir("rename");
        let (pending, file) = PendingZip::create(&dir, "a").unwrap();
        let moved = dir.join("moved.zip");
        drop(file);
        fs::rename(dir.join("a.processing.zip"), &moved).unwrap();
        let file = File::open(&moved).unwrap();

        assert!(pending.complete(file).is_err());
        assert_eq!(names(&dir), ["moved.zip"]);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_folder_with_the_name_is_skipped() {
        let dir = temp_test_dir("folder");
        fs::create_dir(dir.join("a.processing.zip")).unwrap();
        fs::create_dir(dir.join("a.zip")).unwrap();
        let (pending, file) = PendingZip::create(&dir, "a").unwrap();
        assert_eq!(pending.complete(file).unwrap(), dir.join("a_1.zip"));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn existing_files_are_never_overwritten() {
        let dir = temp_test_dir("existing");
        fs::write(dir.join("a.processing.zip"), b"left by a crash").unwrap();
        let (first, first_file) = PendingZip::create(&dir, "a").unwrap();
        let (second, second_file) = PendingZip::create(&dir, "a").unwrap();
        // Appears while the jobs run
        fs::write(dir.join("a.zip"), b"finished earlier").unwrap();

        assert_eq!(second.complete(second_file).unwrap(), dir.join("a_1.zip"));
        assert_eq!(first.complete(first_file).unwrap(), dir.join("a_2.zip"));
        assert_eq!(
            names(&dir),
            ["a.processing.zip", "a.zip", "a_1.zip", "a_2.zip"]
        );
        assert_eq!(
            fs::read(dir.join("a.processing.zip")).unwrap(),
            b"left by a crash"
        );
        assert_eq!(fs::read(dir.join("a.zip")).unwrap(), b"finished earlier");
        fs::remove_dir_all(&dir).unwrap();
    }
}
