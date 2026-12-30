//! Creates a module that starts and passes its tests. It is a copy of `examples/new_module`, which is tested like all other code.

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, fs};

use ecomminux_kernel::is_module_name;

/// The names in the example, which the new module replaces.
const NAME: &str = "new_module";
const TYPE: &str = "NewModule";

macro_rules! example {
    ($($file:literal),* $(,)?) => {
        [$(($file, include_str!(concat!("../../../examples/new_module/", $file)))),*]
    };
}

const EXAMPLE: [(&str, &str); 8] = example![
    "Cargo.toml",
    "build.rs",
    "migrations/0001_new_module.sql",
    "src/lib.rs",
    "src/api.rs",
    "src/commands.rs",
    "src/queries.rs",
    "tests/items.rs",
];

/// Words that Rust does not allow as the name of a module, or that hide something that the code needs.
const WORDS: [&str; 58] = [
    "abstract",
    "alloc",
    "as",
    "async",
    "await",
    "become",
    "box",
    "break",
    "const",
    "continue",
    "core",
    "crate",
    "do",
    "dyn",
    "else",
    "enum",
    "extern",
    "false",
    "final",
    "fn",
    "for",
    "gen",
    "if",
    "impl",
    "in",
    "let",
    "loop",
    "macro",
    "match",
    "mod",
    "move",
    "mut",
    "override",
    "priv",
    "proc_macro",
    "pub",
    "ref",
    "return",
    "self",
    "shop",
    "static",
    "std",
    "struct",
    "super",
    "test",
    "trait",
    "true",
    "try",
    "type",
    "typeof",
    "union",
    "unsafe",
    "unsized",
    "use",
    "virtual",
    "where",
    "while",
    "yield",
];

#[derive(Debug, thiserror::Error)]
pub(crate) enum NotCreated {
    #[error(
        "\"{0}\" cannot be the name of a module. Use 1 to 40 lowercase letters, digits or underscores, start with a \
         letter, and avoid words of Rust and of the platform, such as \"type\" and \"admin\""
    )]
    WrongName(String),
    #[error("the name \"{0}\" is taken by a module or a library of the project")]
    Taken(String),
    #[error("start this in the folder of a project, which has a Cargo.toml with [workspace]")]
    NoProject,
    #[error("{file} has no {missing}, so the module cannot be added there. Nothing was changed")]
    OtherForm { file: String, missing: &'static str },
    #[error("cannot use {file}: {source}")]
    Io { file: String, source: io::Error },
}

fn at(path: &Path) -> impl FnOnce(io::Error) -> NotCreated {
    let file = path.display().to_string();
    move |source| NotCreated::Io { file, source }
}

/// The folder with the project, from the folder of the user upwards.
fn project() -> Result<PathBuf, NotCreated> {
    let here = env::current_dir().map_err(at(Path::new(".")))?;
    let is_project = |folder: &&Path| {
        let file = fs::read_to_string(folder.join("Cargo.toml"));
        file.is_ok_and(|text| text.lines().any(|line| line.trim() == "[workspace]"))
    };
    let found = here.ancestors().find(is_project);
    found.map(Path::to_owned).ok_or(NotCreated::NoProject)
}

/// `gift_cards` becomes `GiftCards`.
fn type_name(name: &str) -> String {
    let words = name.split('_').filter(|word| !word.is_empty());
    let words = words.map(|word| word[..1].to_uppercase() + &word[1..]);
    words.collect()
}

/// Adds a line at the end of a section of a `Cargo.toml`, after the last line for which `beside` is true.
fn add_to_section(
    text: &str,
    section: &str,
    line: &str,
    beside: fn(&str) -> bool,
) -> Option<String> {
    let mut lines: Vec<_> = text.lines().collect();
    let start = lines.iter().position(|line| line.trim() == section)?;
    let own = lines[start + 1..].iter();
    let own = own.take_while(|line| !line.starts_with('['));
    let last = own.enumerate().filter(|(_, line)| beside(line)).last();
    let last = last.map_or(start, |(place, _)| start + 1 + place);
    lines.insert(last + 1, line);
    Some(lines.join("\n") + "\n")
}

/// Adds a module at the end of the list of the shop.
fn add_to_list(text: &str, name: &str, type_name: &str) -> Option<String> {
    let mut lines: Vec<_> = text.lines().map(str::to_owned).collect();
    let is_entry = |line: &String| line.trim().starts_with("Box::new(") && line.ends_with("),");
    let last = lines.iter().rposition(is_entry)?;
    let indent = lines[last].len() - lines[last].trim_start().len();
    let entry = format!("{:indent$}Box::new({name}::{type_name}),", "");
    lines.insert(last + 1, entry);
    Some(lines.join("\n") + "\n")
}

/// All packages, with those of the project. `-` and `_` are the same in code.
fn is_taken(lock: &str, name: &str) -> bool {
    let names = lock.lines().filter_map(|line| line.strip_prefix("name = "));
    let mut names = names.map(|own| own.trim_matches('"').replace('-', "_"));
    names.any(|own| own == name)
}

/// The files that change, with their old and new text.
type Changes = Vec<(PathBuf, String, String)>;

/// Reads and checks everything before the first file is written.
fn plan(project: &Path, name: &str) -> Result<Changes, NotCreated> {
    if !is_module_name(name) || WORDS.contains(&name) || type_name(name).is_empty() {
        return Err(NotCreated::WrongName(name.to_owned()));
    }
    let read = |file: &str| {
        let path = project.join(file);
        fs::read_to_string(&path).map_err(at(&path))
    };
    // A project may not have been built yet.
    let lock = read("Cargo.lock").unwrap_or_default();
    if name == NAME || project.join("modules").join(name).exists() || is_taken(&lock, name) {
        return Err(NotCreated::Taken(name.to_owned()));
    }
    let change = |file: &str, missing, edit: &dyn Fn(&str) -> Option<String>| {
        let old = read(file)?;
        let new = edit(&old).ok_or(NotCreated::OtherForm {
            file: file.to_owned(),
            missing,
        })?;
        Ok((project.join(file), old, new))
    };
    let path = format!("{name} = {{ path = \"modules/{name}\" }}");
    let used = format!("{name}.workspace = true");
    Ok(vec![
        change("Cargo.toml", "[workspace.dependencies]", &|text| {
            let beside = |line: &str| line.contains("path = \"modules/");
            add_to_section(text, "[workspace.dependencies]", &path, beside)
        })?,
        change("shop/Cargo.toml", "[dependencies]", &|text| {
            let beside = |line: &str| line.contains('=');
            add_to_section(text, "[dependencies]", &used, beside)
        })?,
        change("shop/src/lib.rs", "list of modules", &|text| {
            add_to_list(text, name, &type_name(name))
        })?,
    ])
}

fn write_module(folder: &Path, name: &str) -> Result<(), NotCreated> {
    let own = |text: &str| text.replace(NAME, name).replace(TYPE, &type_name(name));
    for (file, text) in EXAMPLE {
        let path = folder.join(own(file));
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(at(parent))?;
        }
        fs::write(&path, own(text)).map_err(at(&path))?;
    }
    Ok(())
}

/// Creates the module and adds it to the shop, or changes nothing.
fn create_in(project: &Path, name: &str) -> Result<(), NotCreated> {
    let changes = plan(project, name)?;
    let folder = project.join("modules").join(name);
    let write = || {
        write_module(&folder, name)?;
        for (path, _, new) in &changes {
            fs::write(path, new).map_err(at(path))?;
        }
        Ok(())
    };
    let written = write();
    if written.is_err() {
        // The folder did not exist before. Nothing more can be done if this fails too, and the first error says why.
        let _ = fs::remove_dir_all(&folder);
        for (path, old, _) in &changes {
            let _ = fs::write(path, old);
        }
    }
    written
}

/// The place of a name in the alphabet decides about the order of lines, and its length about their breaks.
fn format(project: &Path, name: &str) -> bool {
    let folder = project.join("modules").join(name);
    let files = ["build.rs", "src/lib.rs", "tests/items.rs"].map(|file| folder.join(file));
    let done = Command::new("rustfmt")
        .args(["--edition", "2024"])
        .args(files)
        .status();
    done.is_ok_and(|status| status.success())
}

pub(crate) fn create(name: &str, out: &mut impl Write) -> Result<(), NotCreated> {
    let project = project()?;
    create_in(&project, name)?;
    let is_formatted = format(&project, name);
    let next = format!(
        "Created modules/{name}, and added it to the shop.\n\nTest it with a database in DATABASE_URL:\n  \
         cargo test -p {name}\nStart the shop:\n  cargo run --bin ecomminux -- run\nThen replace \"item\" with \
         what your module is about. See docs/guides/add-a-module.md."
    );
    let hint = "rustfmt did not run, so run: cargo fmt --all";
    let told = writeln!(out, "{next}").and_then(|()| match is_formatted {
        true => Ok(()),
        false => writeln!(out, "{hint}"),
    });
    told.map_err(at(Path::new("the output")))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]
mod tests {
    use super::*;

    /// A copy of the files of this project that the command changes.
    struct Copy(PathBuf);

    impl Copy {
        fn new(name: &str) -> Self {
            let own = format!("ecomminux-{name}-{}", std::process::id());
            let copy = Self(env::temp_dir().join(own));
            let project = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
            fs::create_dir_all(copy.0.join("shop/src")).unwrap();
            fs::create_dir_all(copy.0.join("modules/tax")).unwrap();
            for file in FILES {
                fs::copy(project.join(file), copy.0.join(file)).unwrap();
            }
            copy
        }

        fn read(&self, file: &str) -> String {
            fs::read_to_string(self.0.join(file)).unwrap()
        }

        fn all(&self) -> Vec<String> {
            FILES.iter().map(|file| self.read(file)).collect()
        }
    }

    impl Drop for Copy {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    const FILES: [&str; 4] = [
        "Cargo.lock",
        "Cargo.toml",
        "shop/Cargo.toml",
        "shop/src/lib.rs",
    ];

    #[test]
    fn a_module_is_created_and_added_to_the_shop() {
        let copy = Copy::new("created");
        let before = copy.all();
        create_in(&copy.0, "gift_cards").unwrap();
        for (file, _) in EXAMPLE {
            let text = copy.read(&format!(
                "modules/gift_cards/{}",
                file.replace(NAME, "gift_cards")
            ));
            assert!(!text.contains(NAME) && !text.contains(TYPE), "{file}");
        }
        // Each file has one more line, and all others are as before.
        let lines = [
            "",
            "gift_cards = { path = \"modules/gift_cards\" }",
            "gift_cards.workspace = true",
            "        Box::new(gift_cards::GiftCards),",
        ];
        for ((old, new), line) in before.iter().zip(copy.all()).zip(lines) {
            let without: Vec<_> = new.lines().filter(|own| *own != line).collect();
            let old: Vec<_> = old.lines().filter(|own| *own != line).collect();
            assert_eq!(without, old);
            assert_eq!(
                new.lines().filter(|own| *own == line).count() == 1,
                !line.is_empty()
            );
        }
    }

    #[test]
    fn a_wrong_name_changes_nothing() {
        let copy = Copy::new("names");
        let before = copy.all();
        let wrong = [
            "",
            "Gift",
            "gift-cards",
            "9gift",
            "_gift",
            "../gift",
            "type",
            "admin",
            "kernel",
            "pg_x",
        ];
        for name in wrong {
            let refused = create_in(&copy.0, name);
            assert!(matches!(refused, Err(NotCreated::WrongName(_))), "{name}");
        }
        // A module, a library, and one that is written with `-`.
        for name in ["tax", "serde", "ecomminux_http", NAME] {
            let refused = create_in(&copy.0, name);
            assert!(matches!(refused, Err(NotCreated::Taken(_))), "{name}");
        }
        assert_eq!(copy.all(), before);
        assert_eq!(fs::read_dir(copy.0.join("modules")).unwrap().count(), 1);
    }

    #[test]
    fn a_shop_with_another_form_stays_as_it_is() {
        let copy = Copy::new("form");
        fs::write(copy.0.join("shop/src/lib.rs"), "// Empty\n").unwrap();
        let before = copy.all();
        let refused = create_in(&copy.0, "gift_cards");
        assert!(matches!(refused, Err(NotCreated::OtherForm { .. })));
        assert_eq!(copy.all(), before);
        assert!(!copy.0.join("modules/gift_cards").exists());
    }

    #[test]
    fn a_file_that_cannot_be_written_takes_everything_back() {
        let copy = Copy::new("back");
        let list = copy.0.join("shop/src/lib.rs");
        let mut rights = fs::metadata(&list).unwrap().permissions();
        rights.set_readonly(true);
        fs::set_permissions(&list, rights).unwrap();
        let before = copy.all();
        let refused = create_in(&copy.0, "gift_cards");
        assert!(matches!(refused, Err(NotCreated::Io { .. })));
        assert_eq!(copy.all(), before);
        assert!(!copy.0.join("modules/gift_cards").exists());
    }
}
