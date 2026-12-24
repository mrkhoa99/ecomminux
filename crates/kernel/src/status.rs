use std::sync::{Arc, PoisonError, RwLock};

use serde::Serialize;

use crate::Registry;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ModuleState {
    Waiting,
    SettingUp,
    Ready,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ModuleStatus {
    pub name: &'static str,
    pub state: ModuleState,
}

/// The state of every module. Clones share the same data.
#[derive(Clone, Debug)]
pub struct Status(Arc<RwLock<Vec<ModuleStatus>>>);

impl Status {
    pub fn new(registry: &Registry) -> Self {
        let modules = registry.modules().map(|module| ModuleStatus {
            name: module.name(),
            state: ModuleState::Waiting,
        });
        Self(Arc::new(RwLock::new(modules.collect())))
    }

    pub fn modules(&self) -> Vec<ModuleStatus> {
        self.0
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    pub fn all_ready(&self) -> bool {
        self.modules()
            .iter()
            .all(|module| module.state == ModuleState::Ready)
    }

    pub(crate) fn set(&self, name: &str, state: ModuleState) {
        let mut modules = self.0.write().unwrap_or_else(PoisonError::into_inner);
        if let Some(module) = modules.iter_mut().find(|module| module.name == name) {
            module.state = state;
        }
    }
}
