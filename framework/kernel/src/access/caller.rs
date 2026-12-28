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
    Staff { id: i64 },
    App { id: i64, key: i64 },
    Agent { id: i64, key: i64 },
    System(&'static str),
    Visitor(String),
    Customer { id: i64, session: i64 },
}

impl Caller {
    /// A staff member who has proved who they are. Only for sign-in code, the command line and tests.
    pub const fn staff(id: i64) -> Self {
        Self(Who::Staff { id })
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
            Who::Staff { id } | Who::App { id, .. } | Who::Agent { id, .. } => Some(id),
            Who::System(_) | Who::Visitor(_) | Who::Customer { .. } => None,
        }
    }

    /// The ID of a customer who has signed in.
    pub const fn customer_id(&self) -> Option<i64> {
        match self.0 {
            Who::Customer { id, .. } => Some(id),
            _ => None,
        }
    }

    /// Somebody who has not signed in.
    pub const fn is_visitor(&self) -> bool {
        matches!(self.0, Who::Visitor(_))
    }

    /// Everybody on the internet can be one.
    pub(crate) const fn is_shopper(&self) -> bool {
        matches!(self.0, Who::Visitor(_) | Who::Customer { .. })
    }

    pub(super) const fn who(&self) -> &Who {
        &self.0
    }
}

impl fmt::Display for Caller {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.0 {
            Who::Staff { id } => write!(f, "staff {id}"),
            Who::App { id, .. } => write!(f, "app {id}"),
            Who::Agent { id, .. } => write!(f, "agent {id}"),
            Who::System(job) => write!(f, "system {job}"),
            Who::Visitor(id) => write!(f, "visitor {id}"),
            Who::Customer { id, .. } => write!(f, "customer {id}"),
        }
    }
}
