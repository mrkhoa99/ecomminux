//! What staff can choose, for the shop, a market or a channel.

use ecomminux_kernel::command::{CommandError, Database};
use lettre::Address;
use setting::api::{Declared, PlaceOf, Secret, SecretText, Setting};

use crate::api::{EDIT_RESET, EDIT_SERVER};
use crate::send::Failure;

const PLACES: &[&str] = &["catalog.channel", "catalog.market"];

/// Where the code goes in the link, and the link in the text.
const CODE: &str = "{code}";
const LINK: &str = "{link}";

const SERVER: Setting<String> = Setting::text(
    "email.server",
    "The name of the mail server, such as smtp.example.com",
    "",
    is_server,
    "Enter the name of a server, without a port",
)
.also_for(PLACES)
.also_needs(&EDIT_SERVER);

const PORT: Setting<i64> = Setting::number(
    "email.port",
    "The port of the mail server. Usually 587 for starttls, and 465 for tls",
    587,
    (1, 65_535),
)
.also_for(PLACES)
.also_needs(&EDIT_SERVER);

const ENCRYPTION: Setting<String> = Setting::word(
    "email.encryption",
    "How the connection is encrypted. Use none only for a server in your own network",
    "starttls",
    &["starttls", "tls", "none"],
)
.also_for(PLACES)
.also_needs(&EDIT_SERVER);

const USER: Setting<String> = Setting::text(
    "email.user",
    "The user name at the mail server. Empty if it needs none",
    "",
    is_line,
    "Enter at most 200 characters in one line",
)
.also_for(PLACES)
.also_needs(&EDIT_SERVER);

const PASSWORD: Secret = Secret::new(
    "email.password",
    "The password at the mail server",
    "ECOMMINUX_EMAIL_PASSWORD",
)
.also_for(PLACES)
.also_needs(&EDIT_SERVER);

const SENDER: Setting<String> = Setting::text(
    "email.sender",
    "The address that sends the emails. Answers go there too",
    "",
    is_address,
    "Enter an email address",
)
.also_for(PLACES);

const SENDER_NAME: Setting<String> = Setting::text(
    "email.sender_name",
    "The name that customers see as the sender, such as the name of the shop",
    "",
    is_line,
    "Enter at most 200 characters in one line",
)
.also_for(PLACES);

const RESET_LINK: Setting<String> = Setting::text(
    "email.reset_link",
    "The page of your website for a new password. Whoever changes it can take over accounts of customers",
    "",
    is_link,
    "Enter an address with https and one {code}, such as https://example.com/password#{code}",
)
.also_for(PLACES)
.also_needs(&EDIT_RESET);

const RESET_SUBJECT: Setting<String> = Setting::text(
    "email.reset_subject",
    "The subject of the email for a new password",
    "Choose a new password",
    is_subject,
    "Enter 1 to 200 characters in one line",
)
.also_for(PLACES);

const RESET_TEXT: Setting<String> = Setting::text(
    "email.reset_text",
    "The text of the email for a new password. {link} is the place for the link",
    "Somebody has asked for a new password for your account.\n\n\
     To choose one, open this link within an hour:\n{link}\n\n\
     If it was not you, ignore this email. Your password stays the same.\n",
    is_text,
    "Enter a text with {link} in it",
)
.also_for(PLACES)
// The link can become a part of the address of another server.
.also_needs(&EDIT_RESET);

const CONFIRM_LINK: Setting<String> = Setting::text(
    "email.confirm_link",
    "The page of your website where a customer confirms a new email address",
    "",
    is_link,
    "Enter an address with https and one {code}, such as https://example.com/email#{code}",
)
.also_for(PLACES);

const CONFIRM_SUBJECT: Setting<String> = Setting::text(
    "email.confirm_subject",
    "The subject of the email to a new address of a customer",
    "Confirm your new email address",
    is_subject,
    "Enter 1 to 200 characters in one line",
)
.also_for(PLACES);

const CONFIRM_TEXT: Setting<String> = Setting::text(
    "email.confirm_text",
    "The text of the email to a new address of a customer. {link} is the place for the link",
    "Somebody wants to use this email address for an account in our shop.\n\n\
     If it was you, sign in and open this link within an hour:\n{link}\n\n\
     If it was not you, ignore this email. Then nothing changes.\n",
    is_text,
    "Enter a text with {link} in it",
)
.also_for(PLACES);

const WARNING_SUBJECT: Setting<String> = Setting::text(
    "email.warning_subject",
    "The subject of the email to the old address, when a customer wants another one",
    "Your email address will change",
    is_subject,
    "Enter 1 to 200 characters in one line",
)
.also_for(PLACES);

const WARNING_TEXT: Setting<String> = Setting::text(
    "email.warning_text",
    "The text of the email to the old address, when a customer wants another one",
    "Somebody who knows your password wants to use another email address for your account.\n\n\
     If it was you, there is nothing to do.\n\n\
     If it was not you, choose a new password in our shop now. This stops the change, and signs everybody out.\n",
    is_warning,
    "Enter a text",
)
.also_for(PLACES);

const STAFF_LINK: Setting<String> = Setting::text(
    "email.staff_link",
    "The page where staff choose a password. Whoever changes it can take over accounts of staff",
    "",
    is_link,
    "Enter an address with https and one {code}, such as https://staff.example.com/password#{code}",
)
.also_needs(&EDIT_SERVER);

const INVITATION_SUBJECT: Setting<String> = Setting::text(
    "email.invitation_subject",
    "The subject of the email for a new staff member",
    "You can work in the shop now",
    is_subject,
    "Enter 1 to 200 characters in one line",
)
.also_needs(&EDIT_SERVER);

const INVITATION_TEXT: Setting<String> = Setting::text(
    "email.invitation_text",
    "The text of the email for a new staff member. {link} is the place for the link",
    "You have been added to the staff of the shop.\n\n\
     To choose your password, open this link within 3 days:\n{link}\n\n\
     If you do not know this shop, ignore this email.\n",
    is_text,
    "Enter a text with {link} in it",
)
.also_needs(&EDIT_SERVER);

const STAFF_RESET_SUBJECT: Setting<String> = Setting::text(
    "email.staff_reset_subject",
    "The subject of the email for a new password of a staff member",
    "Choose a new password",
    is_subject,
    "Enter 1 to 200 characters in one line",
)
.also_needs(&EDIT_SERVER);

const STAFF_RESET_TEXT: Setting<String> = Setting::text(
    "email.staff_reset_text",
    "The text of the email for a new password of a staff member. {link} is the place for the link",
    "Somebody has asked for a new password for your staff account.\n\n\
     To choose one, open this link within an hour:\n{link}\n\n\
     If it was not you, ignore this email and tell the owner of the shop. Your password stays the same.\n",
    is_text,
    "Enter a text with {link} in it",
)
.also_needs(&EDIT_SERVER);

/// Which text a message has.
#[derive(Clone, Copy)]
pub(crate) enum Text {
    CustomerReset,
    NewAddress,
    /// Without a link.
    OldAddress,
    StaffReset,
    Invitation,
}

pub(crate) fn all() -> Vec<Declared> {
    vec![
        SERVER.declared(),
        PORT.declared(),
        ENCRYPTION.declared(),
        USER.declared(),
        PASSWORD.declared(),
        SENDER.declared(),
        SENDER_NAME.declared(),
        RESET_LINK.declared(),
        RESET_SUBJECT.declared(),
        RESET_TEXT.declared(),
        CONFIRM_LINK.declared(),
        CONFIRM_SUBJECT.declared(),
        CONFIRM_TEXT.declared(),
        WARNING_SUBJECT.declared(),
        WARNING_TEXT.declared(),
        STAFF_LINK.declared(),
        INVITATION_SUBJECT.declared(),
        INVITATION_TEXT.declared(),
        STAFF_RESET_SUBJECT.declared(),
        STAFF_RESET_TEXT.declared(),
    ]
}

/// How to reach the mail server.
pub(crate) struct Server {
    pub(crate) name: String,
    pub(crate) port: u16,
    pub(crate) encryption: String,
    pub(crate) user: String,
    pub(crate) password: Option<SecretText>,
}

pub(crate) struct Sender {
    pub(crate) address: Address,
    pub(crate) name: String,
}

/// A text setting that has no useful default.
async fn needed(
    setting: &Setting<String>,
    database: &Database,
    places: &[PlaceOf],
) -> Result<String, Failure> {
    let value = setting.get(database, places).await?;
    if value.is_empty() {
        return Err(Failure::NotSet(setting.declared().name()));
    }
    Ok(value)
}

pub(crate) async fn server(database: &Database, places: &[PlaceOf]) -> Result<Server, Failure> {
    let user = USER.get(database, places).await?;
    let password = PASSWORD.get(database, places).await?;
    if !user.is_empty() && password.is_none() {
        return Err(Failure::NotSet(PASSWORD.declared().name()));
    }
    let port = PORT.get(database, places).await?;
    Ok(Server {
        name: needed(&SERVER, database, places).await?,
        port: u16::try_from(port).map_err(|_| CommandError::internal("the port is too large"))?,
        encryption: ENCRYPTION.get(database, places).await?,
        user,
        password,
    })
}

pub(crate) async fn sender(database: &Database, places: &[PlaceOf]) -> Result<Sender, Failure> {
    let address = needed(&SENDER, database, places).await?;
    let wrong = |_| CommandError::internal("the sender was checked, but is not an address");
    Ok(Sender {
        address: address.parse().map_err(wrong)?,
        name: SENDER_NAME.get(database, places).await?,
    })
}

/// The subject and the text, with the link in it if there is one.
pub(crate) async fn write(
    database: &Database,
    places: &[PlaceOf],
    text: Text,
    code: &str,
) -> Result<(String, String), Failure> {
    let (link, subject, text) = match text {
        Text::CustomerReset => (Some(&RESET_LINK), &RESET_SUBJECT, &RESET_TEXT),
        Text::NewAddress => (Some(&CONFIRM_LINK), &CONFIRM_SUBJECT, &CONFIRM_TEXT),
        Text::OldAddress => (None, &WARNING_SUBJECT, &WARNING_TEXT),
        Text::StaffReset => (Some(&STAFF_LINK), &STAFF_RESET_SUBJECT, &STAFF_RESET_TEXT),
        Text::Invitation => (Some(&STAFF_LINK), &INVITATION_SUBJECT, &INVITATION_TEXT),
    };
    let subject = subject.get(database, places).await?;
    let text = text.get(database, places).await?;
    let Some(link) = link else {
        return Ok((subject, text));
    };
    let link = needed(link, database, places).await?;
    Ok((subject, text.replace(LINK, &link.replace(CODE, code))))
}

/// Without line breaks, which could add lines to an email.
fn is_line(text: &str) -> bool {
    text.chars().count() <= 200 && !text.contains(char::is_control)
}

fn is_subject(text: &str) -> bool {
    is_line(text) && !text.trim().is_empty()
}

fn is_text(text: &str) -> bool {
    text.contains(LINK) && has_only_lines(text)
}

fn is_warning(text: &str) -> bool {
    !text.trim().is_empty() && has_only_lines(text)
}

fn has_only_lines(text: &str) -> bool {
    let is_wrong = |c: char| c.is_control() && !matches!(c, '\n' | '\r' | '\t');
    !text.contains(is_wrong)
}

fn is_address(text: &str) -> bool {
    text.parse::<Address>().is_ok()
}

fn is_server(text: &str) -> bool {
    let is_part = |part: &str| {
        let allowed = |c: char| c.is_ascii_alphanumeric() || c == '-';
        !part.is_empty() && part.chars().all(allowed)
    };
    text.len() <= 253 && text.split('.').all(is_part)
}

/// Whoever reads the code can take the account. So the link needs encryption, except on the own computer, and the code must not
/// become a part of the name of the server.
fn is_link(text: &str) -> bool {
    let own = |rest: &str| ["localhost", "127.0.0.1"].contains(&server_of(rest).0);
    let rest = match (text.strip_prefix("https://"), text.strip_prefix("http://")) {
        (Some(rest), _) => rest,
        (_, Some(rest)) if own(rest) => rest,
        _ => return false,
    };
    let (server, port, page) = split(rest);
    let is_port = port.is_none_or(|port| port.parse::<u16>().is_ok());
    let is_wrong =
        |c: char| c.is_whitespace() || c.is_control() || matches!(c, '\\' | '<' | '>' | '"');
    is_server(server) && is_port && page.matches(CODE).count() == 1 && !page.contains(is_wrong)
}

fn server_of(rest: &str) -> (&str, Option<&str>) {
    let (server, port, _) = split(rest);
    (server, port)
}

/// The server, the port and the rest of an address without its `https://`.
fn split(rest: &str) -> (&str, Option<&str>, &str) {
    let (server, page) = rest.split_at(rest.find(['/', '?', '#']).unwrap_or(rest.len()));
    match server.split_once(':') {
        Some((server, port)) => (server, Some(port), page),
        None => (server, None, page),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_is_safe_and_has_one_code() {
        for link in [
            "https://example.com/password#{code}",
            "https://shop.example.com:8443/fr?reset={code}",
            "https://example.com#{code}",
            "http://localhost:3000/password/{code}",
            "http://127.0.0.1/{code}",
        ] {
            assert!(is_link(link), "{link}");
        }
        for link in [
            "",
            "https://example.com/password",
            "https://example.com/{code}/{code}",
            "https://{code}.example.com/",
            "https://example.com:{code}/",
            "http://example.com/{code}",
            "http://localhost.example.com/{code}",
            "http://localhost@example.com/{code}",
            "https://shop@example.com/{code}",
            "https://example.com/{code} x",
            "https://example.com/\n{code}",
            "https:///{code}",
            "javascript:alert('{code}')",
        ] {
            assert!(!is_link(link), "{link}");
        }
    }

    #[test]
    fn other_values_cannot_add_lines_to_an_email() {
        assert!(is_line("") && is_line("Müller & Söhne"));
        assert!(!is_line("Shop\r\nBcc: a@example.com") && !is_line(&"x".repeat(201)));
        assert!(is_subject("Neues Passwort") && !is_subject(" ") && !is_subject("a\nb"));
        assert!(is_text("Hello\n{link}\n") && !is_text("Hello") && !is_text("{link}\u{0}"));
        assert!(is_address("shop@example.com"));
        assert!(!is_address("shop") && !is_address("a@example.com\nBcc: b@example.com"));
        assert!(is_server("smtp.example.com") && is_server("127.0.0.1") && is_server("mail"));
        assert!(!is_server("smtp.example.com:587") && !is_server("a..b") && !is_server(""));
    }
}
