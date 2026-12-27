//! Named parts of a module that another module can replace as a whole. The owner exports a [`Service`] as
//! a constant, and lists it with its own implementation in [`Module::services`](crate::Module::services).
//! Another module lists its own in [`Module::replacements`](crate::Module::replacements).

use std::any::{Any, TypeId};
use std::collections::HashMap;
use std::fmt;
use std::marker::PhantomData;
use std::sync::Arc;

use crate::command::CommandError;

/// A part of a module that another module can replace. `T` is a trait, such as `dyn Tax`.
pub struct Service<T: ?Sized> {
    name: &'static str,
    description: &'static str,
    replaced_by: Option<&'static str>,
    form: PhantomData<fn(&T)>,
}

impl<T: ?Sized> Clone for Service<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T: ?Sized> Copy for Service<T> {}

impl<T: ?Sized + Send + Sync + 'static> Service<T> {
    /// `name` is `<module>.<service>`, in lowercase letters, digits and underscores. `description` is a
    /// short text for the operator.
    pub const fn new(name: &'static str, description: &'static str) -> Self {
        Self {
            name,
            description,
            replaced_by: None,
            form: PhantomData,
        }
    }

    /// Says that this service will end, and which one to use instead. Until then, the owner must use what
    /// [`replacement`](Self::replacement) gives.
    #[must_use]
    pub const fn replaced_by(mut self, name: &'static str) -> Self {
        self.replaced_by = Some(name);
        self
    }

    /// The service with the implementation of its owner, for the list in
    /// [`Module::services`](crate::Module::services).
    pub fn offer(&self, own: Arc<T>) -> Offer {
        Offer {
            name: self.name,
            description: self.description,
            replaced_by: self.replaced_by,
            own: Implementation::new(own),
        }
    }

    /// Another implementation, for the list in [`Module::replacements`](crate::Module::replacements).
    pub fn replace(&self, by: Arc<T>) -> Replacement {
        Replacement {
            service: self.name,
            by: Implementation::new(by),
        }
    }

    /// The implementation that this project uses. `services` comes from
    /// [`Database::services`](crate::command::Database::services) or
    /// [`Tx::services`](crate::command::Tx::services).
    pub fn get(&self, services: &Services) -> Result<Arc<T>, CommandError> {
        self.form(&services.used(self.name)?.implementation)
    }

    /// The implementation of another module, if there is one. Only the owner needs this, for a service
    /// that will end.
    pub fn replacement(&self, services: &Services) -> Result<Option<Arc<T>>, CommandError> {
        let used = services.used(self.name)?;
        let other = used.replacement.map(|_| self.form(&used.implementation));
        other.transpose()
    }

    fn form(&self, implementation: &Implementation) -> Result<Arc<T>, CommandError> {
        let form = implementation.value.downcast_ref::<Arc<T>>();
        form.cloned().ok_or_else(|| {
            let name = self.name;
            CommandError::internal(format!("the service {name} is listed for another trait"))
        })
    }
}

/// An `Arc<T>` of a trait `T` that is not known here.
struct Implementation {
    form: TypeId,
    value: Box<dyn Any + Send + Sync>,
}

impl Implementation {
    fn new<T: ?Sized + Send + Sync + 'static>(own: Arc<T>) -> Self {
        Self {
            form: TypeId::of::<T>(),
            value: Box::new(own),
        }
    }
}

/// A service with the implementation of its owner. Made with [`Service::offer`].
pub struct Offer {
    name: &'static str,
    description: &'static str,
    replaced_by: Option<&'static str>,
    own: Implementation,
}

impl Offer {
    pub(crate) fn name(&self) -> &'static str {
        self.name
    }

    pub(crate) fn description(&self) -> &'static str {
        self.description
    }

    pub(crate) fn replaced_by(&self) -> Option<&'static str> {
        self.replaced_by
    }
}

/// Another implementation of a service. Made with [`Service::replace`].
pub struct Replacement {
    service: &'static str,
    by: Implementation,
}

impl Replacement {
    pub(crate) fn service(&self) -> &'static str {
        self.service
    }

    pub(crate) fn fits(&self, offer: &Offer) -> bool {
        self.by.form == offer.own.form
    }
}

/// A service in this project, and who answers.
pub struct UsedService {
    name: &'static str,
    description: &'static str,
    replaced_by: Option<&'static str>,
    replacement: Option<&'static str>,
    implementation: Implementation,
}

impl UsedService {
    pub fn name(&self) -> &'static str {
        self.name
    }

    pub fn description(&self) -> &'static str {
        self.description
    }

    /// The service to use instead, if this one will end.
    pub fn replaced_by(&self) -> Option<&'static str> {
        self.replaced_by
    }

    /// The module whose implementation is used, if it is not the owner.
    pub fn replacement(&self) -> Option<&'static str> {
        self.replacement
    }
}

/// All services of a project. Made by the [`Registry`](crate::Registry).
#[derive(Default)]
pub struct Services {
    list: Vec<UsedService>,
    positions: HashMap<&'static str, usize>,
}

impl fmt::Debug for Services {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let services = self.list.iter();
        f.debug_map()
            .entries(services.map(|service| (service.name, service.replacement)))
            .finish()
    }
}

impl Services {
    /// The registry has checked that every name is there once, and has at most one replacement that fits.
    pub(crate) fn new(
        offers: Vec<Offer>,
        mut replacements: HashMap<&'static str, (&'static str, Replacement)>,
    ) -> Self {
        let used = |offer: Offer| {
            let (replacement, implementation) = match replacements.remove(offer.name) {
                Some((module, other)) => (Some(module), other.by),
                None => (None, offer.own),
            };
            UsedService {
                name: offer.name,
                description: offer.description,
                replaced_by: offer.replaced_by,
                replacement,
                implementation,
            }
        };
        let list: Vec<_> = offers.into_iter().map(used).collect();
        let names = list.iter().enumerate();
        let positions = names.map(|(position, service)| (service.name, position));
        let positions = positions.collect();
        Self { list, positions }
    }

    /// Every service, in the order of the modules.
    pub fn iter(&self) -> impl Iterator<Item = &UsedService> {
        self.list.iter()
    }

    fn used(&self, name: &str) -> Result<&UsedService, CommandError> {
        let position = self.positions.get(name).ok_or_else(|| {
            // Without this, its replacement would silently never be used.
            CommandError::internal(format!("no module lists the service {name}"))
        })?;
        Ok(&self.list[*position])
    }
}
