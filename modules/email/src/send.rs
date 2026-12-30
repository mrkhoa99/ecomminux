//! Writes an email and gives it to the mail server. Never in a transaction.

use std::error::Error;
use std::io;
use std::time::Duration;

use access::api::{StaffMessage, StaffMessageKind, StaffMessenger};
use catalog::api::{OpenMarket, open_market_by_id};
use customer::api::{ConfirmMessage, Messenger, ResetMessage, Sending, WarnMessage};
use ecomminux_kernel::access::Answering;
use ecomminux_kernel::command::{CommandError, Database, Temporary};
use lettre::message::header::{ContentType, Header, HeaderName, HeaderValue};
use lettre::message::{Mailbox, Message};
use lettre::transport::smtp::authentication::Credentials;
use lettre::transport::smtp::extension::ClientId;
use lettre::transport::smtp::{self, AsyncSmtpTransport};
use lettre::{Address, AsyncTransport, Tokio1Executor};
use setting::api::PlaceOf;
use tokio::time::timeout;

use crate::settings::{self, Sender, Server, Text};

/// For each answer of the server.
const ANSWER_WITHIN: Duration = Duration::from_secs(10);
/// For the whole email. A job has 60 seconds, and a request 30.
const SEND_WITHIN: Duration = Duration::from_secs(25);

/// Replaces the services of the modules `customer` and `access`.
pub(crate) struct Mailer;

impl Messenger for Mailer {
    fn reset_password<'a>(
        &'a self,
        database: &'a Database,
        message: &'a ResetMessage,
    ) -> Sending<'a> {
        Box::pin(to_customer(
            database,
            message.channel,
            To::Customer(message),
        ))
    }

    fn confirm_email<'a>(
        &'a self,
        database: &'a Database,
        message: &'a ConfirmMessage,
    ) -> Sending<'a> {
        Box::pin(to_customer(
            database,
            message.channel,
            To::NewAddress(message),
        ))
    }

    fn warn_old_email<'a>(
        &'a self,
        database: &'a Database,
        message: &'a WarnMessage,
    ) -> Sending<'a> {
        Box::pin(to_customer(
            database,
            message.channel,
            To::OldAddress(message),
        ))
    }
}

async fn to_customer(database: &Database, channel: i64, to: To<'_>) -> Result<(), CommandError> {
    let places = places(open_market_by_id(database.read(), channel).await?);
    let sent = send_message(database, &places, to).await;
    sent.map_err(|failure| failure.in_a_job(Some(channel)))
}

impl StaffMessenger for Mailer {
    /// Staff belong to no channel, so the settings of the whole shop count.
    fn send<'a>(&'a self, database: &'a Database, message: &'a StaffMessage) -> Answering<'a, ()> {
        Box::pin(async move {
            let sent = send_message(database, &[], To::Staff(message)).await;
            sent.map_err(|failure| failure.in_a_job(None))
        })
    }
}

/// From the nearest to the farthest.
pub(crate) fn places(open: OpenMarket) -> Vec<PlaceOf> {
    vec![
        ("catalog.channel", open.channel),
        ("catalog.market", open.id),
    ]
}

pub(crate) enum To<'a> {
    Customer(&'a ResetMessage),
    /// A link that shows that the address belongs to the customer.
    NewAddress(&'a ConfirmMessage),
    /// A warning without a link.
    OldAddress(&'a WarnMessage),
    Staff(&'a StaffMessage),
    /// The sender, with a code that does not work.
    Trial,
}

/// Writes and sends one email.
pub(crate) async fn send_message(
    database: &Database,
    places: &[PlaceOf],
    to: To<'_>,
) -> Result<(), Failure> {
    let server = settings::server(database, places).await?;
    let sender = settings::sender(database, places).await?;
    let read = |email: &str| email.parse().map_err(|_| Failure::NoAddress);
    let (address, code, mark, text) = match to {
        // Not with the name of the customer. Anybody can register the address of somebody else with any words as the name, and the
        // shop would send them.
        To::Customer(message) => (
            read(&message.email)?,
            &*message.code,
            "",
            Text::CustomerReset,
        ),
        To::NewAddress(message) => (read(&message.email)?, &*message.code, "", Text::NewAddress),
        To::OldAddress(message) => (read(&message.email)?, "", "", Text::OldAddress),
        To::Staff(message) => {
            let text = match message.kind {
                StaffMessageKind::Invitation => Text::Invitation,
                StaffMessageKind::Reset => Text::StaffReset,
            };
            (read(&message.email)?, &*message.code, "", text)
        }
        To::Trial => {
            let address = sender.address.clone();
            (address, "trial", "[Trial] ", Text::CustomerReset)
        }
    };
    let (subject, text) = settings::write(database, places, text, code).await?;
    let email = write(&sender, address, format!("{mark}{subject}"), text)?;
    let transport = connect(server, &sender)?;
    match timeout(SEND_WITHIN, transport.send(email)).await {
        Ok(Ok(_)) => Ok(()),
        Ok(Err(error)) => Err(Failure::of(&error)),
        Err(_) => Err(Failure::Silent),
    }
}

fn write(sender: &Sender, to: Address, subject: String, text: String) -> Result<Message, Failure> {
    let name = Some(sender.name.clone()).filter(|name| !name.trim().is_empty());
    Message::builder()
        .from(Mailbox::new(name, sender.address.clone()))
        .to(Mailbox::new(None, to))
        .subject(subject)
        .date_now()
        .message_id(Some(new_id(&sender.address)?))
        .header(ContentType::TEXT_PLAIN)
        .header(Automatic)
        .body(text)
        .map_err(|_| CommandError::internal("the email could not be written").into())
}

/// With the domain of the shop. The library would write "localhost", which looks like spam.
fn new_id(sender: &Address) -> Result<String, CommandError> {
    let mut bytes = [0; 16];
    getrandom::fill(&mut bytes)
        .map_err(|_| CommandError::internal("the operating system gave no random bytes"))?;
    let random: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    Ok(format!("<{random}@{}>", sender.domain()))
}

/// Without it, some mailboxes answer that somebody is on holiday.
#[derive(Clone)]
struct Automatic;

impl Header for Automatic {
    fn name() -> HeaderName {
        HeaderName::new_from_ascii_str("Auto-Submitted")
    }
    fn parse(_: &str) -> Result<Self, Box<dyn Error + Send + Sync>> {
        Ok(Self)
    }
    fn display(&self) -> HeaderValue {
        HeaderValue::new(Self::name(), "auto-generated".to_owned())
    }
}

fn connect(server: Server, sender: &Sender) -> Result<AsyncSmtpTransport<Tokio1Executor>, Failure> {
    type Transport = AsyncSmtpTransport<Tokio1Executor>;
    let name = &server.name;
    // The first two check the certificate, and send nothing without encryption.
    let builder = match &*server.encryption {
        "starttls" => Transport::starttls_relay(name),
        "tls" => Transport::relay(name),
        _ => Ok(Transport::builder_dangerous(name)),
    };
    let mut builder = builder
        .map_err(|error| Failure::of(&error))?
        .port(server.port)
        .hello_name(ClientId::Domain(sender.address.domain().to_owned()))
        .timeout(Some(ANSWER_WITHIN));
    if let (false, Some(password)) = (server.user.is_empty(), server.password) {
        let password = password.reveal().to_owned();
        builder = builder.credentials(Credentials::new(server.user, password));
    }
    Ok(builder.build())
}

/// The library says only that there was no connection. The error behind it is about the data: a wrong certificate, or a server that
/// does not speak TLS on this port.
fn is_wrong_encryption(error: &smtp::Error) -> bool {
    let first: Option<&(dyn Error + 'static)> = error.source();
    std::iter::successors(first, |&error| error.source())
        .filter_map(|error| error.downcast_ref::<io::Error>())
        .any(|error| error.kind() == io::ErrorKind::InvalidData)
}

/// Why nothing was sent. It never has an address, a code or a text of the mail server, because that can repeat the address.
#[derive(Debug)]
pub(crate) enum Failure {
    /// The name of the setting.
    NotSet(&'static str),
    NoAddress,
    /// With the number that the server has answered.
    SignIn(String),
    Refused(String),
    Later(String),
    /// The server does not offer what we need.
    NotOffered,
    Certificate,
    Silent,
    Unreachable,
    Other(CommandError),
}

impl From<CommandError> for Failure {
    fn from(error: CommandError) -> Self {
        Self::Other(error)
    }
}

impl Failure {
    fn of(error: &smtp::Error) -> Self {
        if let Some(code) = error.status().map(|code| code.to_string()) {
            return match &*code {
                "530" | "534" | "535" | "538" => Self::SignIn(code),
                _ if error.is_permanent() => Self::Refused(code),
                _ => Self::Later(code),
            };
        }
        if error.is_tls() || is_wrong_encryption(error) {
            Self::Certificate
        } else if error.is_timeout() {
            Self::Silent
        } else if error.is_client() {
            Self::NotOffered
        } else {
            Self::Unreachable
        }
    }

    /// For staff and for the log.
    pub(crate) fn text(&self) -> String {
        match self {
            Self::NotSet(name) => format!("The setting {name} is not set"),
            Self::NoAddress => "The mail server cannot use this kind of address".to_owned(),
            Self::SignIn(code) => {
                format!("The mail server refused the user name or the password ({code})")
            }
            Self::Refused(code) => {
                format!("The mail server refused the sender, the address or the text ({code})")
            }
            Self::Later(code) => format!("The mail server cannot take the email now ({code})"),
            Self::NotOffered => {
                "The mail server does not offer the encryption or the way to sign in".to_owned()
            }
            Self::Certificate => {
                "The connection could not be encrypted, or the certificate is not valid. Check the server, the port and the encryption"
                    .to_owned()
            }
            Self::Silent => "The mail server did not answer in time".to_owned(),
            Self::Unreachable => {
                "The mail server could not be reached. Check the server and the port".to_owned()
            }
            Self::Other(error) => error.to_string(),
        }
    }

    /// Decides whether the job tries again. Staff can repair most things meanwhile.
    fn in_a_job(self, channel: Option<i64>) -> CommandError {
        if let Self::Other(error) = self {
            return error;
        }
        let reason = self.text();
        tracing::warn!(channel, reason, "an email was not sent");
        match self {
            // The next attempt would get the same answer.
            Self::Refused(_) | Self::NoAddress => CommandError::NotFound("mailbox"),
            Self::NotSet(_) | Self::SignIn(_) | Self::NotOffered => CommandError::internal(reason),
            _ => CommandError::Temporary(Temporary::Outside),
        }
    }
}
