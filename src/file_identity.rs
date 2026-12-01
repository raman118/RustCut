use std::io;
use std::path::Path;

pub fn same_existing_file(left: &Path, right: &Path) -> io::Result<bool> {
    let left_metadata = match std::fs::metadata(left) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error),
    };
    let right_metadata = match std::fs::metadata(right) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error),
    };

    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        Ok(left_metadata.dev() == right_metadata.dev()
            && left_metadata.ino() == right_metadata.ino())
    }

    #[cfg(not(unix))]
    {
        let _ = (left_metadata, right_metadata);
        Ok(std::fs::canonicalize(left)? == std::fs::canonicalize(right)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn identifies_symlinks_and_hard_links_as_the_same_file() {
        let directory = tempfile::tempdir().unwrap();
        let original = directory.path().join("source.mp4");
        let symlink = directory.path().join("symlink.mp4");
        let hard_link = directory.path().join("hard-link.mp4");
        std::fs::write(&original, b"source").unwrap();
        std::os::unix::fs::symlink(&original, &symlink).unwrap();
        std::fs::hard_link(&original, &hard_link).unwrap();

        assert!(same_existing_file(&original, &symlink).unwrap());
        assert!(same_existing_file(&original, &hard_link).unwrap());
    }

    #[test]
    fn missing_destinations_are_not_the_same_file() {
        let directory = tempfile::tempdir().unwrap();
        let existing = directory.path().join("source.mp4");
        let missing = directory.path().join("missing.mp4");
        std::fs::write(&existing, b"source").unwrap();

        assert!(!same_existing_file(&existing, &missing).unwrap());
    }
}
