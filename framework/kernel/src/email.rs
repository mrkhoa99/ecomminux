//! Email addresses, as people type them. All modules accept the same ones.

use crate::command::Problems;

const LONGEST: usize = 254;

/// Finds mistakes in typing. Only an email shows whether somebody reads it.
pub fn is_email(text: &str) -> bool {
    let has_parts = text.split_once('@').is_some_and(|(person, server)| {
        !person.is_empty()
            && !server.contains('@')
            && server.contains('.')
            && server.split('.').all(|part| !part.is_empty())
    });
    let is_text = !text.contains(|letter: char| {
        letter.is_whitespace() || letter.is_control() || matches!(letter, '<' | '>' | ',' | ';')
    });
    has_parts && is_text && text.len() <= LONGEST
}

/// The form in which the address of an account is saved and searched. Notes a mistake in the field `email`.
pub fn read_email(text: &str, problems: &mut Problems) -> String {
    let email = text.trim().to_lowercase();
    problems.check(
        is_email(&email),
        "email",
        "invalid",
        "Enter an email address",
    );
    email
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mistakes_in_typing_are_found() {
        let long = |count| format!("{}@example.com", "a".repeat(count));
        for good in ["ada@example.com", "Ada.B+1@mail.example.co.uk", &long(242)] {
            assert!(is_email(good), "{good}");
        }
        for bad in [
            "",
            "ada",
            "ada@",
            "@example.com",
            "ada@example",
            "ada@example..com",
            "ada@example.com.",
            "ada@bob@example.com",
            "a da@example.com",
            "ada\n@example.com",
            "ada,bob@example.com",
            "Ada <ada@example.com>",
            &long(243),
        ] {
            assert!(!is_email(bad), "{bad}");
        }
    }

    #[test]
    fn an_account_has_small_letters() {
        let mut problems = Problems::default();
        assert_eq!(
            read_email(" Ada@Example.com ", &mut problems),
            "ada@example.com"
        );
        assert!(problems.into_result().is_ok());
        let mut problems = Problems::default();
        read_email("ada", &mut problems);
        assert!(problems.into_result().is_err());
    }
}
