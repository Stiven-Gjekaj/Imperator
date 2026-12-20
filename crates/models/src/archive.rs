//! Takes a program and its license out of an archive.
//!
//! The archive never selects a path. The code asks for two members by name and
//! writes them to two fixed files.

use std::fs::File;
use std::io::{self, Read};
use std::path::Path;

use crate::ModelsError;
use crate::disk::{self, fault, write_fault};

/// No member is larger than this. It stops an archive that grows without end.
const LIMIT: u64 = 1 << 30;

/// Writes `member` to `target`. `name` is the name of the archive.
pub fn extract(
    archive: &Path,
    name: &str,
    member: &str,
    target: &Path,
    program: bool,
) -> Result<(), ModelsError> {
    let wrong = |problem: String| ModelsError::Archive {
        name: name.into(),
        problem,
    };
    let file = File::open(archive).map_err(fault(archive))?;
    if name.ends_with(".zip") {
        let mut zip = zip::ZipArchive::new(file).map_err(|error| wrong(error.to_string()))?;
        let mut entry = zip
            .by_name(member)
            .map_err(|error| wrong(format!("{member}: {error}")))?;
        if !entry.is_file() {
            return Err(wrong(format!("{member} is not a file")));
        }
        let size = entry.size();
        return save(&mut entry, size, name, target, program);
    }
    let mut tar = tar::Archive::new(flate2::read::GzDecoder::new(file));
    let entries = tar.entries().map_err(|error| wrong(error.to_string()))?;
    for entry in entries {
        let mut entry = entry.map_err(|error| wrong(error.to_string()))?;
        if entry.path_bytes().as_ref() != member.as_bytes() {
            continue;
        }
        if !entry.header().entry_type().is_file() {
            return Err(wrong(format!("{member} is not a file")));
        }
        let size = entry.size();
        return save(&mut entry, size, name, target, program);
    }
    Err(wrong(format!("{member} is not there")))
}

fn save(
    source: &mut dyn Read,
    size: u64,
    name: &str,
    target: &Path,
    program: bool,
) -> Result<(), ModelsError> {
    let wrong = |problem: String| ModelsError::Archive {
        name: name.into(),
        problem,
    };
    if size > LIMIT {
        return Err(wrong("a file in it is too large".into()));
    }
    disk::replace(target, |file| {
        let mut source = source.take(size);
        let mut block = vec![0; disk::BLOCK];
        let mut done = 0;
        loop {
            let count = match source.read(&mut block) {
                Ok(0) => break,
                Ok(count) => count,
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(error) => return Err(wrong(error.to_string())),
            };
            io::Write::write_all(file, &block[..count])
                .map_err(|error| write_fault(target, name, size - done, error))?;
            done += count as u64;
        }
        if done != size {
            return Err(wrong("a file in it is not complete".into()));
        }
        if program {
            permit(file).map_err(fault(target))?;
        }
        Ok(())
    })
}

#[cfg(unix)]
fn permit(file: &File) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    file.set_permissions(std::fs::Permissions::from_mode(0o755))
}

/// Windows has no permission to start a program.
#[cfg(not(unix))]
fn permit(_: &File) -> io::Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{Folder, tar_gz, zip};

    const MEMBERS: [(&str, &[u8]); 4] = [
        ("stockfish/src/search.cpp", b"source"),
        ("../outside", b"bad"),
        ("stockfish/stockfish-test", b"program"),
        ("stockfish/Copying.txt", b"license"),
    ];

    #[test]
    fn writes_only_the_member_that_the_code_asks_for() {
        for (name, bytes) in [("a.tar.gz", tar_gz(&MEMBERS)), ("a.zip", zip(&MEMBERS))] {
            let folder = Folder::new("extract");
            let archive = folder.write(name, &bytes);
            let out = folder.path().join("in/out");
            std::fs::create_dir_all(&out).unwrap();
            let target = out.join("stockfish");
            extract(&archive, name, "stockfish/stockfish-test", &target, true).unwrap();
            assert_eq!(std::fs::read(&target).unwrap(), b"program");
            assert_eq!(std::fs::read_dir(&out).unwrap().count(), 1, "{name}");
            assert!(!folder.path().join("in/outside").exists());
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let mode = target.metadata().unwrap().permissions().mode();
                assert_eq!(mode & 0o777, 0o755);
            }
        }
    }

    #[test]
    fn refuses_an_archive_with_a_fault_and_leaves_no_file() {
        let good = tar_gz(&MEMBERS);
        let cases = [
            ("a.tar.gz", good[..good.len() / 2].to_vec()),
            ("a.tar.gz", b"not an archive".to_vec()),
            ("a.tar.gz", tar_gz(&MEMBERS[..1])),
            ("a.zip", b"not an archive".to_vec()),
            ("a.zip", zip(&MEMBERS[..1])),
        ];
        for (name, bytes) in cases {
            let folder = Folder::new("faulty");
            let archive = folder.write(name, &bytes);
            let target = folder.path().join("stockfish");
            let error = extract(&archive, name, "stockfish/stockfish-test", &target, true);
            assert!(matches!(error, Err(ModelsError::Archive { .. })));
            assert_eq!(std::fs::read_dir(folder.path()).unwrap().count(), 1);
        }
    }

    #[test]
    fn refuses_a_link_in_the_place_of_the_program() {
        let mut tar = tar::Builder::new(Vec::new());
        let mut header = tar::Header::new_gnu();
        header.set_entry_type(tar::EntryType::Symlink);
        header.set_size(0);
        tar.append_link(&mut header, "stockfish/stockfish-test", "/bin/sh")
            .unwrap();
        let folder = Folder::new("link");
        let bytes = crate::testing::gzip(&tar.into_inner().unwrap());
        let archive = folder.write("a.tar.gz", &bytes);
        let target = folder.path().join("stockfish");
        let result = extract(
            &archive,
            "a.tar.gz",
            "stockfish/stockfish-test",
            &target,
            true,
        );
        assert!(matches!(result, Err(ModelsError::Archive { .. })));
        assert!(!target.exists());
    }
}
