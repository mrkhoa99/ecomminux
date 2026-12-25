use std::any::TypeId;
use std::marker::PhantomData;
use std::panic::{AssertUnwindSafe, catch_unwind};

use super::{Hook, Hooks, Kind, Place, failed};
use crate::command::CommandError;

/// A place where other modules change a value, such as a price. `I` is what they need to know about it,
/// and `V` is the value.
///
/// The hooks cannot read the database, so the same input always gives the same result.
pub struct AdjustPlace<I, V> {
    name: &'static str,
    description: &'static str,
    replaced_by: Option<&'static str>,
    rule: fn(&I, &V) -> bool,
    types: PhantomData<fn(&I) -> V>,
}

type Function<I, V> = Box<dyn Fn(&I, V) -> Result<V, CommandError> + Send + Sync>;

impl<I: 'static, V: 'static> AdjustPlace<I, V> {
    /// `name` is `<module>.<place>`, in lowercase letters, digits and underscores. `description` is a
    /// short text for the operator. `rule` says whether a value is allowed, and is checked after each
    /// hook.
    pub const fn new(
        name: &'static str,
        description: &'static str,
        rule: fn(&I, &V) -> bool,
    ) -> Self {
        Self {
            name,
            description,
            replaced_by: None,
            rule,
            types: PhantomData,
        }
    }

    /// Says that this place will end, and which one to use instead. The owner must run both until then.
    #[must_use]
    pub const fn replaced_by(mut self, name: &'static str) -> Self {
        self.replaced_by = Some(name);
        self
    }

    /// Gives the value to each hook, one after the other. `hooks` comes from
    /// [`Database::hooks`](crate::command::Database::hooks) or [`Tx::hooks`](crate::command::Tx::hooks).
    pub fn run(&self, hooks: &Hooks, input: &I, mut value: V) -> Result<V, CommandError> {
        for (module, function) in hooks.at::<Function<I, V>>(self.name)? {
            let result = catch_unwind(AssertUnwindSafe(|| function(input, value)));
            value = match result {
                Ok(Ok(value)) if (self.rule)(input, &value) => value,
                Ok(Ok(_)) => return Err(failed(self.name, module, "the value is not allowed")),
                Ok(Err(error)) => return Err(failed(self.name, module, &format!("{error:?}"))),
                Err(_) => return Err(failed(self.name, module, "a panic")),
            };
        }
        Ok(value)
    }
}

impl<I: 'static, V: 'static> From<AdjustPlace<I, V>> for Place {
    fn from(place: AdjustPlace<I, V>) -> Self {
        Self {
            name: place.name,
            description: place.description,
            kind: Kind::Adjustment,
            replaced_by: place.replaced_by,
            function: TypeId::of::<Function<I, V>>(),
        }
    }
}

impl Hook {
    /// Changes a value of another module. The function gets the result of the hook before.
    pub fn adjust<I: 'static, V: 'static>(
        place: &AdjustPlace<I, V>,
        function: impl Fn(&I, V) -> Result<V, CommandError> + Send + Sync + 'static,
    ) -> Self {
        let function: Function<I, V> = Box::new(function);
        Self::new(place.name, function)
    }
}
