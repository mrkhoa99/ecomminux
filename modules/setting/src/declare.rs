use std::marker::PhantomData;

use ecomminux_kernel::access::Permission;
use ecomminux_kernel::command::CommandError;
use ecomminux_kernel::hook::{AdjustPlace, Hook, Hooks};

use crate::api::PlaceOf;

pub(crate) const LONGEST_TEXT: usize = 10_000;

/// Is private, so that [`add_settings`] is the only way in.
pub(crate) const SETTINGS: AdjustPlace<(), All> = AdjustPlace::new(
    "setting.settings",
    "Adds settings that staff can change",
    |(), _| true,
);

/// Adds settings to the project. Put the result in the list of [`Module::hooks`](ecomminux_kernel::Module::hooks).
pub fn add_settings(settings: Vec<Declared>) -> Hook {
    Hook::adjust(&SETTINGS, move |(), mut all: All| {
        settings.iter().for_each(|&one| all.add(one));
        Ok(all)
    })
}

/// All settings of the project.
#[derive(Clone, Debug, Default)]
pub(crate) struct All {
    pub(crate) list: Vec<Declared>,
    /// The first mistake. An error of the hook would name only the module, and not the setting.
    mistake: Option<String>,
}

impl All {
    /// `hooks` comes from a command or a read.
    pub(crate) fn of(hooks: &Hooks) -> Result<Self, CommandError> {
        let all = SETTINGS.run(hooks, &(), Self::default())?;
        match all.mistake {
            Some(mistake) => Err(CommandError::internal(mistake)),
            None => Ok(all),
        }
    }

    pub(crate) fn find(&self, name: &str) -> Option<&Declared> {
        self.list.iter().find(|one| one.name == name)
    }

    /// The compiler has checked everything else, see [`Setting`].
    fn add(&mut self, one: Declared) {
        let name = one.name;
        let is_wrong = match one.form {
            Form::Text { default, check, .. } => !default.is_empty() && !check(default),
            _ => false,
        };
        let mistake = if self.find(name).is_some() {
            format!("the setting {name} is added twice")
        } else if is_wrong {
            format!("the default of the setting {name} is not allowed by its own check")
        } else {
            self.list.push(one);
            return;
        };
        self.mistake.get_or_insert(mistake);
    }
}

/// Is it two names with a dot between them?
const fn is_name(text: &str) -> bool {
    let text = text.as_bytes();
    let (mut at, mut dots, mut first) = (0, 0, true);
    while at < text.len() {
        match text[at] {
            b'a'..=b'z' => first = false,
            b'0'..=b'9' | b'_' if !first => {}
            b'.' if !first => {
                dots += 1;
                first = true;
            }
            _ => return false,
        }
        at += 1;
    }
    dots == 1 && !first && text.len() <= 81
}

const fn is_variable(text: &str) -> bool {
    let text = text.as_bytes();
    let mut at = 0;
    while at < text.len() {
        if !matches!(text[at], b'A'..=b'Z' | b'0'..=b'9' | b'_') {
            return false;
        }
        at += 1;
    }
    at > 0
}

const fn is_same(one: &str, other: &str) -> bool {
    let (one, other) = (one.as_bytes(), other.as_bytes());
    let mut at = 0;
    while at < one.len() && at < other.len() && one[at] == other[at] {
        at += 1;
    }
    at == one.len() && at == other.len()
}

const fn has(words: &[&str], word: &str) -> bool {
    let mut at = 0;
    while at < words.len() {
        if is_same(words[at], word) {
            return true;
        }
        at += 1;
    }
    false
}

/// Where a setting can have a value.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Scope {
    /// Is there a value for the whole shop?
    pub(crate) shop: bool,
    /// Each record of these kinds can have one.
    pub(crate) kinds: &'static [&'static str],
    /// And each of these records.
    pub(crate) places: &'static [PlaceOf],
}

impl Scope {
    const SHOP: Self = Self {
        shop: true,
        kinds: &[],
        places: &[],
    };

    const fn also_for(kinds: &'static [&'static str]) -> Self {
        assert!(!kinds.is_empty(), "name at least one kind");
        Self {
            kinds,
            ..Self::SHOP
        }
    }

    const fn only_for(kinds: &'static [&'static str]) -> Self {
        Self {
            shop: false,
            ..Self::also_for(kinds)
        }
    }

    const fn only_in(places: &'static [PlaceOf]) -> Self {
        assert!(!places.is_empty(), "name at least one place");
        Self {
            shop: false,
            kinds: &[],
            places,
        }
    }

    pub(crate) fn allows(&self, kind: &str, id: i64) -> bool {
        self.kinds.contains(&kind) || self.places.contains(&(kind, id))
    }
}

/// Which values are allowed, and the default.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Form {
    YesNo(bool),
    Number {
        default: i64,
        least: i64,
        most: i64,
    },
    Text {
        default: &'static str,
        check: fn(&str) -> bool,
        /// For people, such as "Enter an email address".
        message: &'static str,
    },
    Word {
        default: &'static str,
        words: &'static [&'static str],
    },
    /// Has the name of the variable.
    Secret(&'static str),
}

/// A setting without its Rust type, for the list of a module.
#[derive(Clone, Copy, Debug)]
pub struct Declared {
    pub(crate) name: &'static str,
    pub(crate) description: &'static str,
    pub(crate) scope: Scope,
    pub(crate) form: Form,
    /// Besides `setting.edit`.
    pub(crate) needs: Option<&'static Permission>,
}

/// A setting with values of the type `T`: `bool`, `i64` or `String`. Make it a constant: then a wrong name, an empty description
/// or a default that is not allowed is an error of the compiler:
///
/// ```compile_fail
/// use setting::api::Setting;
/// const MOST: Setting<i64> = Setting::number("shop.most", "Pieces for each buyer", 11, (1, 10));
/// println!("{}", MOST.declared().name());
/// ```
pub struct Setting<T> {
    pub(crate) declared: Declared,
    form: PhantomData<fn() -> T>,
}

impl<T> Setting<T> {
    const fn declare(name: &'static str, description: &'static str, form: Form) -> Self {
        assert!(is_name(name), "the name must be such as email.sender");
        assert!(
            !description.trim_ascii().is_empty(),
            "the description is empty"
        );
        Self {
            declared: Declared {
                name,
                description,
                scope: Scope::SHOP,
                form,
                needs: None,
            },
            form: PhantomData,
        }
    }

    /// The shop has a value, and each record of these kinds can have another one, such as `catalog.channel`. Without this, there is
    /// only the value of the shop.
    #[must_use]
    pub const fn also_for(mut self, kinds: &'static [&'static str]) -> Self {
        self.declared.scope = Scope::also_for(kinds);
        self
    }

    /// There is no value for the whole shop: each record of these kinds has its own one, or the default.
    #[must_use]
    pub const fn only_for(mut self, kinds: &'static [&'static str]) -> Self {
        self.declared.scope = Scope::only_for(kinds);
        self
    }

    /// Only these records have the setting, such as `catalog.channel` and 3. The IDs must be the same in each database of the project,
    /// so this is for your own project, and not for a module that others use.
    #[must_use]
    pub const fn only_in(mut self, places: &'static [PlaceOf]) -> Self {
        self.declared.scope = Scope::only_in(places);
        self
    }

    /// Whoever changes it needs this permission too, and not only `setting.edit`. For a setting with which somebody could get more
    /// permissions, such as the server that sends the codes for new passwords.
    #[must_use]
    pub const fn also_needs(mut self, permission: &'static Permission) -> Self {
        self.declared.needs = Some(permission);
        self
    }

    /// For the list of the module.
    pub const fn declared(&self) -> Declared {
        self.declared
    }
}

impl Setting<bool> {
    /// `name` is `<module>.<setting>`. `description` is for staff.
    pub const fn yes_no(name: &'static str, description: &'static str, default: bool) -> Self {
        Self::declare(name, description, Form::YesNo(default))
    }
}

impl Setting<i64> {
    /// A whole number from `least` to `most`.
    pub const fn number(
        name: &'static str,
        description: &'static str,
        default: i64,
        (least, most): (i64, i64),
    ) -> Self {
        assert!(
            least <= default && default <= most,
            "the default is not allowed"
        );
        let form = Form::Number {
            default,
            least,
            most,
        };
        Self::declare(name, description, form)
    }
}

impl Setting<String> {
    /// A text of at most 10,000 characters. `check` says whether it is allowed, and `message` tells people what to enter. The
    /// default can be empty, for "not set yet", also if `check` refuses that.
    pub const fn text(
        name: &'static str,
        description: &'static str,
        default: &'static str,
        check: fn(&str) -> bool,
        message: &'static str,
    ) -> Self {
        let form = Form::Text {
            default,
            check,
            message,
        };
        Self::declare(name, description, form)
    }

    /// One of several words.
    pub const fn word(
        name: &'static str,
        description: &'static str,
        default: &'static str,
        words: &'static [&'static str],
    ) -> Self {
        assert!(has(words, default), "the default is not one of the words");
        Self::declare(name, description, Form::Word { default, words })
    }
}

/// A password or a key. It comes from the environment. Without that, staff can save it, and it is encrypted in the database. It is
/// never in an answer or the log.
pub struct Secret {
    pub(crate) declared: Declared,
}

impl Secret {
    /// `variable` is the name in the environment, such as `ECOMMINUX_EMAIL_PASSWORD`.
    pub const fn new(
        name: &'static str,
        description: &'static str,
        variable: &'static str,
    ) -> Self {
        assert!(is_name(name), "the name must be such as email.sender");
        assert!(
            !description.trim_ascii().is_empty(),
            "the description is empty"
        );
        assert!(
            is_variable(variable),
            "the variable must have only capital letters, digits and _"
        );
        Self {
            declared: Declared {
                name,
                description,
                scope: Scope::SHOP,
                form: Form::Secret(variable),
                needs: None,
            },
        }
    }

    /// The shop has a value, and each record of these kinds can have another one, such as `catalog.channel`. Without this, there is
    /// only the value of the shop.
    #[must_use]
    pub const fn also_for(mut self, kinds: &'static [&'static str]) -> Self {
        self.declared.scope = Scope::also_for(kinds);
        self
    }

    /// There is no value for the whole shop: each record of these kinds has its own one, or the default.
    #[must_use]
    pub const fn only_for(mut self, kinds: &'static [&'static str]) -> Self {
        self.declared.scope = Scope::only_for(kinds);
        self
    }

    /// Only these records have the setting, such as `catalog.channel` and 3. The IDs must be the same in each database of the project,
    /// so this is for your own project, and not for a module that others use.
    #[must_use]
    pub const fn only_in(mut self, places: &'static [PlaceOf]) -> Self {
        self.declared.scope = Scope::only_in(places);
        self
    }

    /// Whoever changes it needs this permission too, and not only `setting.edit`. For a setting with which somebody could get more
    /// permissions, such as the server that sends the codes for new passwords.
    #[must_use]
    pub const fn also_needs(mut self, permission: &'static Permission) -> Self {
        self.declared.needs = Some(permission);
        self
    }

    /// For the list of the module.
    pub const fn declared(&self) -> Declared {
        self.declared
    }
}

impl Declared {
    pub fn name(&self) -> &'static str {
        self.name
    }

    pub(crate) fn default(&self) -> Option<String> {
        match self.form {
            Form::YesNo(default) => Some(default.to_string()),
            Form::Number { default, .. } => Some(default.to_string()),
            Form::Text { default, .. } | Form::Word { default, .. } => Some(default.to_owned()),
            Form::Secret(_) => None,
        }
    }

    /// What people must enter, if this value is not allowed.
    pub(crate) fn mistake(&self, value: &str) -> Option<String> {
        let (valid, message) = match self.form {
            Form::YesNo(_) => (
                matches!(value, "true" | "false"),
                "Enter true or false".to_owned(),
            ),
            Form::Number { least, most, .. } => {
                let number = value.parse::<i64>();
                let valid = number.is_ok_and(|n| (least..=most).contains(&n));
                (
                    valid,
                    format!("Enter a whole number from {least} to {most}"),
                )
            }
            Form::Text { check, message, .. } => {
                if value.chars().count() > LONGEST_TEXT {
                    return Some(format!("Enter at most {LONGEST_TEXT} characters"));
                }
                (check(value), message.to_owned())
            }
            Form::Word { words, .. } => (
                words.contains(&value),
                format!("Enter one of: {}", words.join(", ")),
            ),
            Form::Secret(variable) => (
                false,
                format!(
                    "This is a secret. Save it at /v1/admin/setting/secrets, or set the variable {variable}"
                ),
            ),
        };
        (!valid).then_some(message)
    }
}
