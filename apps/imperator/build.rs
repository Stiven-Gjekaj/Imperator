//! Compiles the window and puts the translations into the program.

use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::{env, fs};

fn main() {
    let home = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("cargo sets it"));
    let out = PathBuf::from(env::var("OUT_DIR").expect("cargo sets it"));
    let source = home.join("lang");
    println!("cargo:rerun-if-changed={}", source.display());
    println!("cargo:rerun-if-env-changed=IMPERATOR_TEST_LANGUAGE");

    // The compiler of the window wants the folders of gettext.
    let target = out.join("lang");
    let _ = fs::remove_dir_all(&target);
    fs::create_dir_all(&target).expect("the build folder accepts files");
    let mut list = String::from("const LANGUAGES: &[(&str, &str)] = &[\n");
    let mut add = |code: &str, text: &str| {
        let folder = target.join(code).join("LC_MESSAGES");
        fs::create_dir_all(&folder).expect("the build folder accepts files");
        let file = folder.join("imperator.po");
        fs::write(&file, text).expect("the build folder accepts files");
        writeln!(list, "    ({code:?}, include_str!({file:?})),").expect("a text has space");
    };
    for (code, text) in files(&source) {
        add(&code, &text);
    }
    // A test language shows each text in brackets. A text with no brackets is
    // not in the template.
    if env::var_os("IMPERATOR_TEST_LANGUAGE").is_some() {
        let template = fs::read_to_string(source.join("imperator.pot")).expect("the template");
        add("xx", &brackets(&template));
    }
    list += "];\n";
    fs::write(out.join("languages.rs"), list).expect("the build folder accepts files");

    let mut config = slint_build::CompilerConfiguration::new()
        .with_default_translation_context(slint_build::DefaultTranslationContext::None);
    // The compiler refuses a folder with no language.
    if fs::read_dir(&target).is_ok_and(|mut entries| entries.next().is_some()) {
        config = config.with_bundled_translations(target);
    }
    slint_build::compile_with_config("ui/main.slint", config).expect("the .slint files compile");
}

fn files(folder: &Path) -> Vec<(String, String)> {
    let entries = fs::read_dir(folder).expect("the folder of the languages");
    let paths = entries.map(|entry| entry.expect("a file").path());
    let mut files: Vec<(String, String)> = paths
        .filter(|path| path.extension().is_some_and(|end| end == "po"))
        .map(|path| {
            let code = path.file_stem().expect("a name").to_string_lossy();
            let text = fs::read_to_string(&path).expect("a text in UTF-8");
            (code.into_owned(), text)
        })
        .collect();
    files.sort();
    files
}

fn brackets(template: &str) -> String {
    let mut text = String::new();
    let mut ids: Vec<&str> = Vec::new();
    for line in template.lines() {
        if let Some(id) = line.strip_prefix("msgid ") {
            ids = vec![id.trim_matches('"')];
        } else if let Some(id) = line.strip_prefix("msgid_plural ") {
            ids.push(id.trim_matches('"'));
        }
        let form = match line {
            "msgstr \"\"" | "msgstr[0] \"\"" => ids.first(),
            "msgstr[1] \"\"" => ids.last(),
            _ => None,
        };
        match form.filter(|id| !id.is_empty()) {
            Some(id) => {
                let name = line.trim_end_matches(" \"\"");
                writeln!(text, "{name} \"[{id}]\"").expect("a text has space");
            }
            None => writeln!(text, "{line}").expect("a text has space"),
        }
    }
    text
}
