//! Named places where other modules add a check or adjust a value. The owner of a place exports it as a
//! constant, and other modules list their [`Hook`]s for it in [`Module::hooks`](crate::Module::hooks).

mod adjust;
mod check;

use std::any::{Any, TypeId};
use std::collections::HashMap;
use std::fmt;
use std::sync::Arc;

use crate::command::CommandError;

pub use adjust::AdjustPlace;
pub use check::{CheckFunction, CheckPlace, Checking};

/// What the hooks at a place can do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Refuse, with a reason.
    Check,
    /// Give back a new value.
    Adjustment,
}

impl fmt::Display for Kind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Check => "check",
            Self::Adjustment => "adjustment",
        })
    }
}

/// A [`CheckPlace`] or [`AdjustPlace`], for the list in [`Module::places`](crate::Module::places).
#[derive(Clone, Copy, Debug)]
pub struct Place {
    name: &'static str,
    description: &'static str,
    kind: Kind,
    replaced_by: Option<&'static str>,
    /// The type of the functions at this place.
    function: TypeId,
}

impl Place {
    pub fn name(&self) -> &'static str {
        self.name
    }

    pub fn description(&self) -> &'static str {
        self.description
    }

    pub fn kind(&self) -> Kind {
        self.kind
    }

    /// The place to use instead, if this one will end.
    pub fn replaced_by(&self) -> Option<&'static str> {
        self.replaced_by
    }
}

/// Code that a module adds at a place. Made with [`Hook::check`] or [`Hook::adjust`].
#[derive(Clone)]
pub struct Hook {
    place: &'static str,
    function_type: TypeId,
    function: Arc<dyn Any + Send + Sync>,
}

impl Hook {
    fn new<F: Send + Sync + 'static>(place: &'static str, function: F) -> Self {
        Self {
            place,
            function_type: TypeId::of::<F>(),
            function: Arc::new(function),
        }
    }

    pub(crate) fn place(&self) -> &'static str {
        self.place
    }

    pub(crate) fn fits(&self, place: &Place) -> bool {
        self.function_type == place.function
    }
}

/// A place in this project, and the hooks there.
pub struct PlaceHooks {
    place: Place,
    hooks: Vec<(&'static str, Hook)>,
}

impl PlaceHooks {
    pub fn place(&self) -> &Place {
        &self.place
    }

    /// The module of each hook, in the order in which they run.
    pub fn modules(&self) -> impl Iterator<Item = &'static str> {
        self.hooks.iter().map(|(module, _)| *module)
    }
}

/// All places of a project with their hooks. Made by the [`Registry`](crate::Registry).
#[derive(Default)]
pub struct Hooks {
    list: Vec<PlaceHooks>,
    positions: HashMap<&'static str, usize>,
}

impl fmt::Debug for Hooks {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let places = self.list.iter();
        f.debug_map()
            .entries(places.map(|p| (p.place.name, p.modules().collect::<Vec<_>>())))
            .finish()
    }
}

impl Hooks {
    /// The registry has checked that every name is there once.
    pub(crate) fn new(places: Vec<Place>, hooks: Vec<(&'static str, Hook)>) -> Self {
        let positions: HashMap<_, _> = places
            .iter()
            .enumerate()
            .map(|(position, place)| (place.name, position))
            .collect();
        let empty = |place| PlaceHooks {
            place,
            hooks: Vec::new(),
        };
        let mut list: Vec<_> = places.into_iter().map(empty).collect();
        for (module, hook) in hooks {
            if let Some(&position) = positions.get(hook.place) {
                list[position].hooks.push((module, hook));
            }
        }
        Self { list, positions }
    }

    /// Every place, in the order of the modules.
    pub fn iter(&self) -> impl Iterator<Item = &PlaceHooks> {
        self.list.iter()
    }

    /// The functions at a place, each with its module.
    fn at<F: 'static>(
        &self,
        place: &'static str,
    ) -> Result<impl Iterator<Item = (&'static str, &F)>, CommandError> {
        let position = self.positions.get(place).ok_or_else(|| {
            // Without this, its hooks would silently never run.
            CommandError::internal(format!("no module lists the place {place}"))
        })?;
        let hooks = self.list[*position].hooks.iter();
        Ok(hooks.filter_map(|(module, hook)| Some((*module, hook.function.downcast_ref::<F>()?))))
    }
}

/// A hook made a mistake. The log says which one, and the caller gets no details.
fn failed(place: &str, module: &str, cause: &str) -> CommandError {
    tracing::error!(place, module, cause, "a hook failed");
    CommandError::internal(format!("the hook of {module} at {place} failed"))
}
