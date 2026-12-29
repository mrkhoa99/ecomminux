use std::fmt;

/// Who a request comes from. It says who the caller is, not what they may do: that is looked up again
/// for each request.
///
/// As text, it is the kind and the ID, such as `staff 12`. That text never changes, and never means
/// someone else.
#[derive(Clone, Debug)]
pub struct Caller(Who);

#[derive(Clone, Debug)]
pub(super) enum Who {
    /// With the ID of the sign-in, if the request comes from outside.
    Staff {
        id: i64,
        sign_in: Option<i64>,
    },
    App {
        id: i64,
        key: i64,
    },
    Agent {
        id: i64,
        key: i64,
    },
    System(&'static str),
    Visitor(String),
    Customer {
        id: i64,
        session: i64,
    },
}

impl Caller {
    /// A staff member who has proved who they are. Only for sign-in code, the command line and tests.
    pub const fn staff(id: i64) -> Self {
        Self(Who::Staff { id, sign_in: None })
    }

    /// The platform itself, with the name of the job. It may do everything, so never use it for a
    /// request from outside.
    pub const fn system(job: &'static str) -> Self {
        Self(Who::System(job))
    }

    /// Someone who has not signed in. The ID must be random and different for each visitor, because
    /// visitors with the same ID share their retry keys. It is saved, so do not use a secret.
    pub fn visitor(id: impl Into<String>) -> Self {
        Self(Who::Visitor(id.into()))
    }

    pub(super) const fn customer(id: i64, session: i64) -> Self {
        Self(Who::Customer { id, session })
    }

    pub(super) const fn signed_in(id: i64, sign_in: i64) -> Self {
        let sign_in = Some(sign_in);
        Self(Who::Staff { id, sign_in })
    }

    pub(super) const fn app(id: i64, key: i64) -> Self {
        Self(Who::App { id, key })
    }

    pub(super) const fn agent(id: i64, key: i64) -> Self {
        Self(Who::Agent { id, key })
    }

    /// The ID of a staff member, app or agent. A customer has [`customer_id`](Self::customer_id), because the same number means
    /// somebody else there.
    pub const fn id(&self) -> Option<i64> {
        match self.0 {
            Who::Staff { id, .. } | Who::App { id, .. } | Who::Agent { id, .. } => Some(id),
            Who::System(_) | Who::Visitor(_) | Who::Customer { .. } => None,
        }
    }

    /// The ID of the access key that an app or agent has used.
    pub(super) const fn key(&self) -> Option<i64> {
        match self.0 {
            Who::App { key, .. } | Who::Agent { key, .. } => Some(key),
            _ => None,
        }
    }

    /// The ID of the sign-in of a staff member, so that it can be ended. A customer has [`session_id`](Self::session_id).
    pub const fn sign_in_id(&self) -> Option<i64> {
        match self.0 {
            Who::Staff { sign_in, .. } => sign_in,
            _ => None,
        }
    }

    /// The [`id`](Self::id) of a caller that was saved as text, such as 12 in `agent 12`.
    pub fn id_in(text: &str) -> Option<i64> {
        let (kind, id) = text.split_once(' ')?;
        let is_number = id.bytes().all(|byte| byte.is_ascii_digit());
        (matches!(kind, "staff" | "app" | "agent") && is_number)
            .then(|| id.parse().ok())
            .flatten()
    }

    /// For work that goes on later as this staff member, app or agent. `None` for everybody else. It has no secret in it, but
    /// whoever can write this text can act as the caller. So only save it in a table of your module. The work of a staff member
    /// goes on after they have signed out.
    pub fn for_later(&self) -> Option<String> {
        match self.0 {
            Who::Staff { .. } => Some(self.to_string()),
            Who::App { key, .. } | Who::Agent { key, .. } => Some(format!("{self} key {key}")),
            _ => None,
        }
    }

    /// The caller that [`for_later`](Self::for_later) has written. What they may do is looked up again, and an access key that
    /// was cancelled does not work any more.
    pub fn from_earlier(text: &str) -> Option<Self> {
        let words: Vec<_> = text.split(' ').collect();
        match words[..] {
            ["staff", id] => Some(Self::staff(id.parse().ok()?)),
            ["app", id, "key", key] => Some(Self::app(id.parse().ok()?, key.parse().ok()?)),
            ["agent", id, "key", key] => Some(Self::agent(id.parse().ok()?, key.parse().ok()?)),
            _ => None,
        }
    }

    /// The ID of a customer who has signed in.
    pub const fn customer_id(&self) -> Option<i64> {
        match self.0 {
            Who::Customer { id, .. } => Some(id),
            _ => None,
        }
    }

    /// The ID of the session of a customer, so that it can be ended.
    pub const fn session_id(&self) -> Option<i64> {
        match self.0 {
            Who::Customer { session, .. } => Some(session),
            _ => None,
        }
    }

    /// The platform itself.
    pub const fn is_system(&self) -> bool {
        matches!(self.0, Who::System(_))
    }

    /// An AI agent, which works for a staff member.
    pub const fn is_agent(&self) -> bool {
        matches!(self.0, Who::Agent { .. })
    }

    /// Somebody who has not signed in.
    pub const fn is_visitor(&self) -> bool {
        matches!(self.0, Who::Visitor(_))
    }

    /// A visitor or a customer. Everybody on the internet can be one.
    pub const fn is_shopper(&self) -> bool {
        matches!(self.0, Who::Visitor(_) | Who::Customer { .. })
    }

    pub(super) const fn who(&self) -> &Who {
        &self.0
    }
}

impl fmt::Display for Caller {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.0 {
            Who::Staff { id, .. } => write!(f, "staff {id}"),
            Who::App { id, .. } => write!(f, "app {id}"),
            Who::Agent { id, .. } => write!(f, "agent {id}"),
            Who::System(job) => write!(f, "system {job}"),
            Who::Visitor(id) => write!(f, "visitor {id}"),
            Who::Customer { id, .. } => write!(f, "customer {id}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_caller_can_go_on_later() {
        for (caller, text) in [
            (Caller::staff(12), "staff 12"),
            (Caller::signed_in(12, 3), "staff 12"),
            (Caller::app(12, 3), "app 12 key 3"),
            (Caller::agent(12, 3), "agent 12 key 3"),
        ] {
            assert_eq!(caller.for_later().as_deref(), Some(text));
            let again = Caller::from_earlier(text).unwrap();
            assert_eq!(again.for_later().as_deref(), Some(text));
        }
        for caller in [
            Caller::system("staff"),
            Caller::visitor("staff 12"),
            Caller::customer(12, 1),
        ] {
            assert_eq!(caller.for_later(), None);
        }
        for text in [
            "",
            "staff",
            "app 12",
            "system 12",
            "staff 12 key 3",
            "app x key 3",
        ] {
            assert!(Caller::from_earlier(text).is_none(), "{text}");
        }
    }

    #[test]
    fn only_staff_apps_and_agents_have_an_id_in_their_text() {
        for caller in [Caller::staff(12), Caller::app(12, 1), Caller::agent(12, 1)] {
            assert_eq!(Caller::id_in(&caller.to_string()), Some(12));
        }
        let customer = Caller::customer(12, 1);
        // A visitor can have any text as its ID.
        for caller in [
            customer,
            Caller::system("staff"),
            Caller::visitor("staff 12"),
        ] {
            assert_eq!(Caller::id_in(&caller.to_string()), None);
        }
        for text in [
            "",
            "staff",
            "staff ",
            "staff x",
            "staff +1",
            "staff 1 2",
            "staff 99999999999999999999",
        ] {
            assert_eq!(Caller::id_in(text), None, "{text}");
        }
    }
}
