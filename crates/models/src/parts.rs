//! The files that Imperator can get. `scripts/fetch_models.py` has the same
//! addresses and hashes.

use crate::ModelsError;

/// The license of a part, for the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct License {
    pub name: &'static str,
    /// The page with the source and the text of the license.
    pub url: &'static str,
}

/// One file to download.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Part {
    /// The name for a person.
    pub title: String,
    /// The name of the file. It is different for each part.
    pub name: String,
    pub url: String,
    /// The size of the download in bytes.
    pub size: u64,
    pub sha256: String,
    pub license: License,
    /// True if nobody can play without this part.
    pub necessary: bool,
    pub kind: Kind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    /// The file goes into the folder as it is.
    Model,
    /// An archive with a program. Only these two members come out of it.
    Program {
        /// The folder in the models folder, and the name of the program
        /// without its suffix.
        name: String,
        program: String,
        license: String,
    },
}

const MAIA: License = License {
    name: "AGPL-3.0",
    url: "https://huggingface.co/bqrio/maia3-onnx",
};
const STOCKFISH: License = License {
    name: "GPL-3.0",
    url: "https://github.com/official-stockfish/Stockfish",
};
const MAIA_URL: &str =
    "https://huggingface.co/bqrio/maia3-onnx/resolve/923df9a2e9396b54a09b168bb858ebbd5e5b76bc/";
const STOCKFISH_URL: &str =
    "https://github.com/official-stockfish/Stockfish/releases/download/sf_19/";

/// The name after `maia3-`, the size, and the hash.
const MODELS: [(&str, u64, &str); 7] = [
    (
        "5m.fp16",
        10_755_531,
        "ca22fc3031975932e693f9758149302efc177749165443ed52de828add8864fa",
    ),
    (
        "5m.fp32",
        20_968_519,
        "02944645ab2454f628aa814887e5d4bdcd1b4f58b1aed6cfdbd1bbfbc55b7e4a",
    ),
    (
        "23m.fp16",
        45_790_054,
        "c093e4c54ead1ca51a4a52135c0f21f64b8639a0469d128fea0d0cdeb6fac1c7",
    ),
    (
        "23m.fp32",
        91_018_126,
        "b0469eda3eba7b934de4c7356768f0dc4fd640aa45ae5df031cd1efd6b63545d",
    ),
    (
        "79m.fp16",
        156_141_484,
        "f0a383dbca0223dd9101bcc45a4094aaecfa45d535fc89b0064cdbbe30f06243",
    ),
    (
        "79m.fp16.history",
        156_141_348,
        "7cbad622698119e446a86ba9be8b50c0164c1755c8ac8a3a8fea478859f1df51",
    ),
    (
        "79m.fp32",
        311_720_935,
        "fbdf7d32b41184c1fb6f352ed901c4cf1b60e93a71b6708c5e9e4c7ca0805c04",
    ),
];

/// The model that lets a person play quickly.
pub(crate) const SMALL: &str = "5m.fp16";
/// The model with the measured levels.
pub(crate) const LARGE: &str = "79m.fp16.history";

/// The system, the processor, the archive, its size, and its hash.
const BUILDS: [(&str, &str, &str, u64, &str); 6] = [
    (
        "macos",
        "aarch64",
        "stockfish-macos-universal.tar.gz",
        82_323_876,
        "a1f0e3bcc5a6927a11fe6fc8e54a779754645f3c2bae2cf13420fd1957adaa77",
    ),
    (
        "macos",
        "x86_64",
        "stockfish-macos-universal.tar.gz",
        82_323_876,
        "a1f0e3bcc5a6927a11fe6fc8e54a779754645f3c2bae2cf13420fd1957adaa77",
    ),
    (
        "linux",
        "x86_64",
        "stockfish-linux-x86-64-universal.tar.gz",
        81_388_977,
        "9defc0d4e55d49c65a6d042f3e571a39fcea499ade6dbe741b53b8c65e03611f",
    ),
    (
        "linux",
        "aarch64",
        "stockfish-linux-arm64-universal.tar.gz",
        80_181_250,
        "fe26cfd1d9db4c8af3d21e24d9ff34cacb31c1f940085a7583da11796f2bac01",
    ),
    (
        "windows",
        "x86_64",
        "stockfish-windows-x86-64-universal.zip",
        81_431_614,
        "3c8bf1f9ea66a09350a40df4f632288285ac206d99f33ab5842c408fc30b48a7",
    ),
    (
        "windows",
        "aarch64",
        "stockfish-windows-arm64-universal.zip",
        80_190_536,
        "8372ad3f0d7276deb2c70f801f541ec7db463219fc6d9c7592864e542aa4f401",
    ),
];

/// The parts of a full installation on this computer, in the order of the
/// download. The first two are necessary to play.
pub fn parts() -> Result<Vec<Part>, ModelsError> {
    Ok(vec![stockfish()?, model(SMALL), model(LARGE)])
}

/// Each file that this crate knows for this computer. A person can have more
/// files than [`parts`] in a folder.
pub fn all() -> Result<Vec<Part>, ModelsError> {
    let models = MODELS.iter().map(|(name, ..)| model(name));
    Ok(std::iter::once(stockfish()?).chain(models).collect())
}

fn model(wanted: &str) -> Part {
    let (kind, size, sha256) = MODELS
        .into_iter()
        .find(|(name, ..)| *name == wanted)
        .expect("the table has each model that the code names");
    let (parameters, rest) = kind.split_once('.').unwrap_or((kind, ""));
    let name = format!("maia3-{kind}.onnx");
    Part {
        title: format!("Maia-3 {} ({rest})", parameters.to_uppercase()),
        url: format!("{MAIA_URL}{name}"),
        name,
        size,
        sha256: sha256.into(),
        license: MAIA,
        necessary: kind == SMALL,
        kind: Kind::Model,
    }
}

fn stockfish() -> Result<Part, ModelsError> {
    build(std::env::consts::OS, std::env::consts::ARCH)
}

fn build(system: &str, machine: &str) -> Result<Part, ModelsError> {
    let (.., archive, size, sha256) = BUILDS
        .into_iter()
        .find(|build| (build.0, build.1) == (system, machine))
        .ok_or_else(|| ModelsError::NoBuild {
            system: system.into(),
            machine: machine.into(),
        })?;
    let (base, suffix) = match archive.strip_suffix(".zip") {
        Some(base) => (base, ".exe"),
        None => (archive.trim_end_matches(".tar.gz"), ""),
    };
    Ok(Part {
        title: "Stockfish 19".into(),
        name: archive.into(),
        url: format!("{STOCKFISH_URL}{archive}"),
        size,
        sha256: sha256.into(),
        license: STOCKFISH,
        necessary: true,
        kind: Kind::Program {
            name: "stockfish".into(),
            program: format!("stockfish/{base}{suffix}"),
            license: "stockfish/Copying.txt".into(),
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stockfish_and_the_small_model_come_first() {
        let parts = parts().unwrap();
        let names: Vec<_> = parts[1..].iter().map(|part| part.name.as_str()).collect();
        assert!(matches!(parts[0].kind, Kind::Program { .. }));
        assert_eq!(names, ["maia3-5m.fp16.onnx", "maia3-79m.fp16.history.onnx"]);
        let necessary: Vec<_> = parts.iter().map(|part| part.necessary).collect();
        assert_eq!(necessary, [true, true, false]);
    }

    /// The script is the other copy of the table, so the two must agree.
    #[test]
    fn the_script_has_the_same_addresses_and_hashes() {
        let script = include_str!("../../../scripts/fetch_models.py");
        assert!(script.contains(MAIA_URL.rsplit_once("resolve/").unwrap().1));
        assert!(script.contains(STOCKFISH_URL));
        for (name, _, sha256) in MODELS {
            assert!(script.contains(&format!("\"maia3-{name}.onnx\": \"{sha256}\"")));
        }
        for (system, machine, ..) in BUILDS {
            let part = build(system, machine).unwrap();
            let base = part.name.trim_end_matches(".zip");
            let base = base.trim_end_matches(".tar.gz");
            let (_, after) = script.split_once(&format!("\"{base}\",")).unwrap();
            let (entry, _) = after.split_once("),").unwrap();
            assert!(entry.contains(&format!("\"{}\"", &part.name[base.len()..])));
            assert!(entry.contains(&part.sha256));
        }
    }

    #[test]
    fn says_that_a_system_has_no_stockfish() {
        let error = build("plan9", "mips").unwrap_err();
        assert_eq!(
            error.to_string(),
            "There is no Stockfish for plan9 on mips."
        );
    }

    #[test]
    fn the_program_on_windows_has_its_suffix() {
        let Kind::Program { program, .. } = build("windows", "x86_64").unwrap().kind else {
            panic!("Stockfish is a program");
        };
        assert_eq!(program, "stockfish/stockfish-windows-x86-64-universal.exe");
    }
}
