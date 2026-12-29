//! What other modules and projects can use.

pub use crate::for_steps::{
    WaitingFor, count_wrong_answer, email_of, may_act_as, must_not_be_blocked, roles_of,
    staff_with_email, waiting_for,
};
pub use crate::key::AccessKey;
pub(crate) use crate::manage::CALLER;
pub use crate::manage::{
    AddAgent, AddApp, AddOwner, AddRole, AddStaff, CancelKey, CreateKey, EditRole, GiveRole,
    MANAGE, RemoveRole, RenewAgent, SwitchOff, SwitchOn, TakeRole,
};
pub use crate::messenger::{MESSENGER, StaffMessage, StaffMessageKind, StaffMessenger};
pub use crate::step::{
    BEFORE_PASSWORD, BEFORE_SIGN_IN, NewPassword, SIGN_IN_STEPS, SignInStep, SigningIn, Steps,
    add_step,
};
