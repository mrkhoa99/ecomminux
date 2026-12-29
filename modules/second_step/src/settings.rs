//! Who needs the step.

use access::api::roles_of;
use ecomminux_kernel::command::{CommandError, Database};
use setting::api::{Declared, Setting};

use crate::api::MANAGE;

const NEEDED_FOR: Setting<String> = Setting::word(
    "second_step.needed_for",
    "Who needs a code from the phone to sign in. nobody: the step is off, also for those who have a phone. free: only those who \
     have set up a phone. roles: also everybody with a role from second_step.roles. everybody: all staff",
    "free",
    &["nobody", "free", "roles", "everybody"],
)
.also_needs(&MANAGE);

const ROLES: Setting<String> = Setting::text(
    "second_step.roles",
    "The IDs of the roles that need a code from the phone, such as 1,3. The role 1 is the owner. Only for the value roles",
    "",
    |text| read_roles(text).is_some(),
    "Enter IDs of roles with commas between them, such as 1,3",
)
.also_needs(&MANAGE);

const SHOP_NAME: Setting<String> = Setting::text(
    "second_step.shop_name",
    "The name that the app on the phone shows",
    "Shop",
    is_name,
    "Enter 1 to 50 characters in one line, without a colon",
);

pub(crate) fn all() -> Vec<Declared> {
    vec![
        NEEDED_FOR.declared(),
        ROLES.declared(),
        SHOP_NAME.declared(),
    ]
}

fn read_roles(text: &str) -> Option<Vec<i64>> {
    let read = |part: &str| part.trim().parse().ok().filter(|&id: &i64| id > 0);
    text.split(',').map(read).collect()
}

fn is_name(text: &str) -> bool {
    !text.trim().is_empty()
        && text.chars().count() <= 50
        && !text.contains(|letter: char| letter.is_control() || letter == ':')
}

pub(crate) async fn shop_name(database: &Database) -> Result<String, CommandError> {
    SHOP_NAME.get(database, &[]).await
}

/// `has_phone` is about this staff member.
pub(crate) async fn is_needed(
    database: &Database,
    staff: i64,
    has_phone: bool,
) -> Result<bool, CommandError> {
    match &*NEEDED_FOR.get(database, &[]).await? {
        "nobody" => Ok(false),
        "free" => Ok(has_phone),
        "roles" if !has_phone => {
            let needed = ROLES.get(database, &[]).await?;
            let needed = read_roles(&needed).unwrap_or_default();
            let own = roles_of(database.read(), staff).await?;
            Ok(own.iter().any(|role| needed.contains(role)))
        }
        _ => Ok(true),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roles_are_ids_with_commas() {
        assert_eq!(read_roles("1"), Some(vec![1]));
        assert_eq!(read_roles("1, 3"), Some(vec![1, 3]));
        for wrong in ["", "Marketing", "1,", "0", "-1", "1;2"] {
            assert_eq!(read_roles(wrong), None, "{wrong}");
        }
        assert!(is_name("Müller & Söhne") && !is_name(" ") && !is_name("a:b") && !is_name("a\nb"));
    }
}
