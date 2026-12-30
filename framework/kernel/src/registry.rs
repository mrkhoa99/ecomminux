use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use crate::Module;
use crate::access::{Guards, KERNEL_PERMISSIONS};
use crate::api::{Endpoint, LoadKind};
use crate::change::Follower;
use crate::encryption::{Encryption, InvalidKeys, KEYS_VARIABLE};
use crate::file::{Accept, LARGEST_FILE};
use crate::hook::{Hooks, Place};
use crate::index::IndexKind;
use crate::job::{JobFollower, JobKind};
use crate::record::Recorder;
use crate::report::Reporter;
use crate::round::Round;
use crate::service::{Offer, Replacement, Services};

const MAX_NAME_LENGTH: usize = 40;

/// A mistake in the module list. It is always found before any storage changes.
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum RegistryError {
    #[error(
        "module name {0:?} is not allowed: use 1 to 40 lowercase letters, digits or underscores, \
         start with a letter, and avoid reserved names"
    )]
    InvalidName(String),
    #[error("two modules are named \"{0}\"")]
    DuplicateName(&'static str),
    #[error("module \"{module}\" needs module \"{needs}\", which is not in the module list")]
    MissingModule {
        module: &'static str,
        needs: &'static str,
    },
    #[error("these modules need each other: {}", .0.join(" -> "))]
    Cycle(Vec<&'static str>),
    #[error(
        "module \"{module}\", storage change {change}: \"-- no-transaction\" is not allowed, \
         because a failed change must leave nothing behind"
    )]
    ChangeWithoutTransaction { module: &'static str, change: i64 },
    #[error(
        "module \"{module}\", permission {permission:?}: the name must be \"{module}.\" and 1 to 40 \
         lowercase letters, digits or underscores, starting with a letter"
    )]
    InvalidPermission {
        module: &'static str,
        permission: &'static str,
    },
    #[error("module \"{module}\" declares the permission \"{permission}\" twice")]
    DuplicatePermission {
        module: &'static str,
        permission: &'static str,
    },
    #[error("module \"{module}\", permission \"{permission}\": the description is empty")]
    PermissionWithoutDescription {
        module: &'static str,
        permission: &'static str,
    },
    #[error(
        "module \"{module}\", place {place:?}: the name must be \"{module}.\" and 1 to 40 lowercase \
         letters, digits or underscores, starting with a letter"
    )]
    InvalidPlace {
        module: &'static str,
        place: &'static str,
    },
    #[error("module \"{module}\" lists the place \"{place}\" twice")]
    DuplicatePlace {
        module: &'static str,
        place: &'static str,
    },
    #[error("module \"{module}\", place \"{place}\": the description is empty")]
    PlaceWithoutDescription {
        module: &'static str,
        place: &'static str,
    },
    #[error(
        "module \"{module}\", place \"{place}\": it is replaced by \"{by}\", which is not another place \
         of this module"
    )]
    UnknownReplacement {
        module: &'static str,
        place: &'static str,
        by: &'static str,
    },
    #[error(
        "module \"{module}\" has a hook at the place \"{place}\", which no module in the list offers"
    )]
    UnknownPlace {
        module: &'static str,
        place: &'static str,
    },
    #[error(
        "module \"{module}\" has a hook at the place \"{place}\", but for other types. Use the \
         constant of the module that offers the place"
    )]
    WrongHook {
        module: &'static str,
        place: &'static str,
    },
    #[error("module \"{module}\", service {service:?}: {problem}")]
    WrongService {
        module: &'static str,
        service: &'static str,
        problem: &'static str,
    },
    #[error("module \"{module}\", replacement of {service:?}: {problem}")]
    WrongReplacement {
        module: &'static str,
        service: &'static str,
        problem: &'static str,
    },
    #[error(
        "the service \"{service}\" is replaced by more than one module: {}. Keep one of them",
        .modules.join(", ")
    )]
    ReplacedTwice {
        service: &'static str,
        modules: Vec<&'static str>,
    },
    #[error("module \"{module}\", kind of file {kind:?}: {problem}")]
    WrongFileKind {
        module: &'static str,
        kind: &'static str,
        problem: &'static str,
    },
    #[error("module \"{module}\", job {job:?}: {problem}")]
    WrongJob {
        module: &'static str,
        job: &'static str,
        problem: &'static str,
    },
    #[error("module \"{module}\", round {round:?}: {problem}")]
    WrongRound {
        module: &'static str,
        round: &'static str,
        problem: &'static str,
    },
    #[error("module \"{module}\": {problem}")]
    Refused {
        module: &'static str,
        problem: String,
    },
    #[error("module \"{module}\", follower {follower:?}: {problem}")]
    WrongFollower {
        module: &'static str,
        follower: &'static str,
        problem: &'static str,
    },
    #[error(
        "the modules \"{first}\" and \"{second}\" both keep a record of the commands. Keep one of them"
    )]
    TwoRecorders {
        first: &'static str,
        second: &'static str,
    },
    #[error(
        "the modules \"{first}\" and \"{second}\" both send reports of errors. Keep one of them"
    )]
    TwoReporters {
        first: &'static str,
        second: &'static str,
    },
    #[error(
        "module \"{first}\" and module \"{second}\" both decide who may do what: a project can have only one \
         such module"
    )]
    TwoGatekeepers {
        first: &'static str,
        second: &'static str,
    },
    #[error(
        "module \"{first}\" and module \"{second}\" both sign customers in: a project can have only one such module"
    )]
    TwoSessions {
        first: &'static str,
        second: &'static str,
    },
    #[error(
        "module \"{first}\" and module \"{second}\" both follow jobs: a project can have only one such module"
    )]
    TwoJobFollowers {
        first: &'static str,
        second: &'static str,
    },
    #[error("{InvalidKeys}")]
    InvalidEncryptionKeys,
    #[error("module \"{module}\", index {index:?}: {problem}")]
    WrongIndex {
        module: &'static str,
        index: &'static str,
        problem: &'static str,
    },
}

const WRONG_NAME: &str = "the name must be the name of the module, a dot, and 1 to 40 lowercase letters, \
     digits or underscores, starting with a letter";
const TWICE: &str = "it is listed twice";

/// The checked module list. Each module comes after the modules it needs.
pub struct Registry {
    modules: Vec<Box<dyn Module>>,
    hooks: Arc<Hooks>,
    services: Arc<Services>,
    encryption: Arc<Encryption>,
    file_kinds: Vec<Accept>,
    jobs: Vec<JobKind>,
    followers: Vec<Follower>,
    indexes: Vec<IndexKind>,
    rounds: Vec<Round>,
    job_follower: Option<Arc<dyn JobFollower>>,
    recorder: Option<Arc<dyn Recorder>>,
    guards: Guards,
    reporter: Option<Arc<dyn Reporter>>,
}

impl Registry {
    pub fn new(modules: Vec<Box<dyn Module>>) -> Result<Self, RegistryError> {
        check_names(&modules)?;
        check_needs(&modules)?;
        check_changes(&modules)?;
        check_permissions(&modules)?;
        let modules = sort(modules)?;
        let hooks = Arc::new(collect_hooks(&modules)?);
        let services = Arc::new(collect_services(&modules)?);
        let encryption = read_keys(&std::env::var(KEYS_VARIABLE).unwrap_or_default())?;
        let file_kinds = collect_file_kinds(&modules)?;
        let jobs = collect_jobs(&modules)?;
        let rounds = collect_rounds(&modules)?;
        let followers = collect_followers(&modules)?;
        let indexes = collect_indexes(&modules, &followers)?;
        let recorder = only_one(&modules, |module| module.recorder())
            .map_err(|(first, second)| RegistryError::TwoRecorders { first, second })?;
        let gatekeeper = only_one(&modules, |module| module.gatekeeper())
            .map_err(|(first, second)| RegistryError::TwoGatekeepers { first, second })?;
        let sessions = only_one(&modules, |module| module.sessions())
            .map_err(|(first, second)| RegistryError::TwoSessions { first, second })?;
        let guards = Guards {
            gatekeeper,
            sessions,
        };
        let job_follower = only_one(&modules, |module| module.follower_of_jobs())
            .map_err(|(first, second)| RegistryError::TwoJobFollowers { first, second })?;
        let reporter = only_one(&modules, |module| module.reporter())
            .map_err(|(first, second)| RegistryError::TwoReporters { first, second })?;
        let registry = Self {
            modules,
            hooks,
            services,
            encryption,
            file_kinds,
            jobs,
            rounds,
            job_follower,
            followers,
            indexes,
            recorder,
            guards,
            reporter,
        };
        for module in &registry.modules {
            let module = module.as_ref();
            let refused = |problem| RegistryError::Refused {
                module: module.name(),
                problem,
            };
            module.check(&registry).map_err(refused)?;
        }
        Ok(registry)
    }

    /// The endpoints of every module, each with the name of the module.
    pub fn endpoints(&self) -> Vec<(&'static str, Endpoint)> {
        let own = |module: &dyn Module| {
            let name = module.name();
            module.endpoints().into_iter().map(move |e| (name, e))
        };
        self.modules().flat_map(own).collect()
    }

    /// Everything that can be loaded from a file. A load with addresses in several versions is there once.
    pub fn loads(&self) -> Vec<LoadKind> {
        let mut loads: Vec<LoadKind> = Vec::new();
        for (_, endpoint) in self.endpoints() {
            if let Some(load) = endpoint.load_kind()
                && loads.iter().all(|known| known.name() != load.name())
            {
                loads.push(load.clone());
            }
        }
        loads
    }

    pub fn modules(&self) -> impl Iterator<Item = &dyn Module> {
        self.modules.iter().map(|module| &**module)
    }

    /// Every place in the project, with its hooks.
    pub fn hooks(&self) -> &Hooks {
        &self.hooks
    }

    /// Every service in the project, with the implementation that is used.
    pub fn services(&self) -> &Services {
        &self.services
    }

    /// The kinds of files of every module.
    pub fn file_kinds(&self) -> &[Accept] {
        &self.file_kinds
    }

    /// The jobs of every module.
    pub fn jobs(&self) -> &[JobKind] {
        &self.jobs
    }

    /// What every module does again and again on a worker.
    pub fn rounds(&self) -> &[Round] {
        &self.rounds
    }

    pub(crate) fn shared_job_follower(&self) -> Option<Arc<dyn JobFollower>> {
        self.job_follower.clone()
    }

    /// The followers of every module.
    pub fn followers(&self) -> &[Follower] {
        &self.followers
    }

    /// The indexes of every module.
    pub fn indexes(&self) -> &[IndexKind] {
        &self.indexes
    }

    /// The module that keeps a record of the commands, if there is one.
    pub fn recorder(&self) -> Option<&Arc<dyn Recorder>> {
        self.recorder.as_ref()
    }

    pub(crate) fn shared_recorder(&self) -> Option<Arc<dyn Recorder>> {
        self.recorder.clone()
    }

    pub fn reporter(&self) -> Option<&Arc<dyn Reporter>> {
        self.reporter.as_ref()
    }

    pub(crate) fn shared_guards(&self) -> Guards {
        self.guards.clone()
    }

    pub(crate) fn shared_hooks(&self) -> Arc<Hooks> {
        Arc::clone(&self.hooks)
    }

    /// For tests: the keys, instead of those in the environment. Use it before
    /// [`Database::new`](crate::command::Database::new).
    pub fn with_encryption_keys(mut self, keys: &str) -> Result<Self, RegistryError> {
        self.encryption = read_keys(keys)?;
        Ok(self)
    }

    pub(crate) fn shared_encryption(&self) -> Arc<Encryption> {
        Arc::clone(&self.encryption)
    }

    pub(crate) fn shared_services(&self) -> Arc<Services> {
        Arc::clone(&self.services)
    }
}

/// The names of two modules that both have what a project can have only once.
type Two = (&'static str, &'static str);

fn only_one<T>(
    modules: &[Box<dyn Module>],
    find: impl Fn(&dyn Module) -> Option<T>,
) -> Result<Option<T>, Two> {
    let mut found: Option<(&'static str, T)> = None;
    for module in modules {
        let Some(one) = find(module.as_ref()) else {
            continue;
        };
        let second = module.name();
        if let Some((first, _)) = found {
            return Err((first, second));
        }
        found = Some((second, one));
    }
    Ok(found.map(|(_, one)| one))
}

fn read_keys(keys: &str) -> Result<Arc<Encryption>, RegistryError> {
    let keys = Encryption::read(keys);
    keys.map(Arc::new)
        .map_err(|InvalidKeys| RegistryError::InvalidEncryptionKeys)
}

fn check_names(modules: &[Box<dyn Module>]) -> Result<(), RegistryError> {
    let mut seen = HashSet::new();
    for module in modules {
        let name = module.name();
        if !is_module_name(name) {
            return Err(RegistryError::InvalidName(name.to_owned()));
        }
        if !seen.insert(name) {
            return Err(RegistryError::DuplicateName(name));
        }
    }
    Ok(())
}

/// Can a module have this name?
///
/// Names become part of SQL text, so this is also a security check. `/v1/admin` has the requests of staff.
#[must_use]
pub fn is_module_name(name: &str) -> bool {
    is_word(name)
        && !name.starts_with("pg_")
        && !["public", "information_schema", "kernel", "admin"].contains(&name)
}

fn is_word(name: &str) -> bool {
    let allowed = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_';
    name.starts_with(|c: char| c.is_ascii_lowercase())
        && name.len() <= MAX_NAME_LENGTH
        && name.chars().all(allowed)
}

fn check_needs(modules: &[Box<dyn Module>]) -> Result<(), RegistryError> {
    let names: HashSet<_> = modules.iter().map(|module| module.name()).collect();
    for module in modules {
        for needs in module.needs() {
            if !names.contains(needs) {
                return Err(RegistryError::MissingModule {
                    module: module.name(),
                    needs,
                });
            }
        }
    }
    Ok(())
}

fn check_changes(modules: &[Box<dyn Module>]) -> Result<(), RegistryError> {
    for module in modules {
        if let Some(migrator) = module.migrations()
            && let Some(change) = migrator.iter().find(|change| change.no_tx)
        {
            return Err(RegistryError::ChangeWithoutTransaction {
                module: module.name(),
                change: change.version,
            });
        }
    }
    Ok(())
}

/// Two modules cannot declare the same permission, because its name starts with the module's name.
fn check_permissions(modules: &[Box<dyn Module>]) -> Result<(), RegistryError> {
    for module in modules {
        let mut seen = HashSet::new();
        let name = module.name();
        for declared in module.permissions() {
            let permission = declared.name();
            if !is_name_of(name, permission) {
                return Err(RegistryError::InvalidPermission {
                    module: name,
                    permission,
                });
            }
            if !seen.insert(permission) {
                return Err(RegistryError::DuplicatePermission {
                    module: name,
                    permission,
                });
            }
            if declared.description().trim().is_empty() {
                return Err(RegistryError::PermissionWithoutDescription {
                    module: name,
                    permission,
                });
            }
        }
    }
    Ok(())
}

/// Is it the name of the module, a dot, and one word?
fn is_name_of(module: &str, name: &str) -> bool {
    let rest = name
        .strip_prefix(module)
        .and_then(|rest| rest.strip_prefix('.'));
    rest.is_some_and(is_word)
}

/// Checks the places and hooks. `modules` is sorted, so the hooks are too.
fn collect_hooks(modules: &[Box<dyn Module>]) -> Result<Hooks, RegistryError> {
    let mut places: Vec<Place> = Vec::new();
    for module in modules {
        let own = module.places();
        check_places(module.name(), &own)?;
        places.extend(own);
    }
    let mut hooks = Vec::new();
    for module in modules {
        let name = module.name();
        for hook in module.hooks() {
            let place = hook.place();
            let known = places.iter().find(|known| known.name() == place);
            let known = known.ok_or(RegistryError::UnknownPlace {
                module: name,
                place,
            })?;
            if !hook.fits(known) {
                return Err(RegistryError::WrongHook {
                    module: name,
                    place,
                });
            }
            hooks.push((name, hook));
        }
    }
    Ok(Hooks::new(places, hooks))
}

fn check_places(module: &'static str, places: &[Place]) -> Result<(), RegistryError> {
    let mut seen = HashSet::new();
    for listed in places {
        let place = listed.name();
        if !is_name_of(module, place) {
            return Err(RegistryError::InvalidPlace { module, place });
        }
        if !seen.insert(place) {
            return Err(RegistryError::DuplicatePlace { module, place });
        }
        if listed.description().trim().is_empty() {
            return Err(RegistryError::PlaceWithoutDescription { module, place });
        }
        if let Some(by) = listed.replaced_by()
            && (by == place || !places.iter().any(|other| other.name() == by))
        {
            return Err(RegistryError::UnknownReplacement { module, place, by });
        }
    }
    Ok(())
}

/// Checks the services and their replacements.
fn collect_services(modules: &[Box<dyn Module>]) -> Result<Services, RegistryError> {
    let mut offers = Vec::new();
    for module in modules {
        let own = module.services();
        if let Some((service, problem)) = wrong_offer(module.name(), &own) {
            return Err(RegistryError::WrongService {
                module: module.name(),
                service,
                problem,
            });
        }
        offers.extend(own);
    }
    let mut found: HashMap<_, Vec<(&'static str, Replacement)>> = HashMap::new();
    for module in modules {
        let name = module.name();
        for replacement in module.replacements() {
            let service = replacement.service();
            let others = found.entry(service).or_default();
            let problem = match offers.iter().find(|offer| offer.name() == service) {
                None => "no module in the list offers this service",
                Some(offer) if !replacement.fits(offer) => {
                    "it is for another trait. Use the constant of the module that offers the service"
                }
                Some(_) if others.iter().any(|(other, _)| *other == name) => TWICE,
                Some(_) => {
                    others.push((name, replacement));
                    continue;
                }
            };
            return Err(RegistryError::WrongReplacement {
                module: name,
                service,
                problem,
            });
        }
    }
    // In the order of the services, so that the message is the same at every start.
    let names = offers.iter().map(Offer::name);
    let several = |name: &&'static str| found.get(name).is_some_and(|all| all.len() > 1);
    if let Some(service) = names.into_iter().find(several) {
        let modules = found[service].iter().map(|(module, _)| *module).collect();
        return Err(RegistryError::ReplacedTwice { service, modules });
    }
    let only = |(service, mut all): (_, Vec<_>)| Some((service, all.pop()?));
    let replacements = found.into_iter().filter_map(only).collect();
    Ok(Services::new(offers, replacements))
}

/// The first service with a mistake, and what is wrong.
fn wrong_offer(module: &str, offers: &[Offer]) -> Option<(&'static str, &'static str)> {
    let mut seen = HashSet::new();
    offers.iter().find_map(|offer| {
        let name = offer.name();
        let is_other = |by| by != name && offers.iter().any(|other| other.name() == by);
        let problem = if !is_name_of(module, name) {
            WRONG_NAME
        } else if !seen.insert(name) {
            TWICE
        } else if offer.description().trim().is_empty() {
            "the description is empty"
        } else if !offer.replaced_by().is_none_or(is_other) {
            "it will end, but this module has no other service with the name of the new one"
        } else {
            return None;
        };
        Some((name, problem))
    })
}

fn collect_file_kinds(modules: &[Box<dyn Module>]) -> Result<Vec<Accept>, RegistryError> {
    let permissions = modules.iter().flat_map(|module| module.permissions());
    let permissions: HashSet<_> = permissions
        .chain(KERNEL_PERMISSIONS)
        .map(|permission| permission.name())
        .collect();
    let mut seen = HashSet::new();
    let mut all = Vec::new();
    for module in modules {
        for accept in module.file_kinds() {
            let kind = accept.kind();
            let problem = if !is_name_of(module.name(), kind.name()) {
                WRONG_NAME
            } else if !seen.insert(kind.name()) {
                TWICE
            } else if kind.types().is_empty() {
                "it accepts no type"
            } else if !(1..=LARGEST_FILE).contains(&kind.largest()) {
                "the largest size must be 1 byte to 1 GB"
            } else if !permissions.contains(kind.permission().name()) {
                "no module declares its permission"
            } else {
                all.push(accept);
                continue;
            };
            return Err(RegistryError::WrongFileKind {
                module: module.name(),
                kind: kind.name(),
                problem,
            });
        }
    }
    Ok(all)
}

fn collect_jobs(modules: &[Box<dyn Module>]) -> Result<Vec<JobKind>, RegistryError> {
    let mut all: Vec<JobKind> = Vec::new();
    for module in modules {
        for job in module.jobs() {
            let problem = if !is_name_of(module.name(), job.name()) {
                Some(WRONG_NAME)
            } else if all.iter().any(|other| other.name() == job.name()) {
                Some(TWICE)
            } else {
                job.problem()
            };
            if let Some(problem) = problem {
                return Err(RegistryError::WrongJob {
                    module: module.name(),
                    job: job.name(),
                    problem,
                });
            }
            all.push(job);
        }
    }
    Ok(all)
}

fn collect_rounds(modules: &[Box<dyn Module>]) -> Result<Vec<Round>, RegistryError> {
    let mut all: Vec<Round> = Vec::new();
    for module in modules {
        for round in module.rounds() {
            let problem = if !is_name_of(module.name(), round.name()) {
                Some(WRONG_NAME)
            } else if all.iter().any(|other| other.name() == round.name()) {
                Some(TWICE)
            } else {
                round.problem()
            };
            if let Some(problem) = problem {
                return Err(RegistryError::WrongRound {
                    module: module.name(),
                    round: round.name(),
                    problem,
                });
            }
            all.push(round);
        }
    }
    Ok(all)
}

fn collect_followers(modules: &[Box<dyn Module>]) -> Result<Vec<Follower>, RegistryError> {
    let mut all: Vec<Follower> = Vec::new();
    for module in modules {
        for follower in module.followers() {
            let problem = if !is_name_of(module.name(), follower.name()) {
                WRONG_NAME
            } else if all.iter().any(|other| other.name() == follower.name()) {
                TWICE
            } else {
                all.push(follower);
                continue;
            };
            return Err(RegistryError::WrongFollower {
                module: module.name(),
                follower: follower.name(),
                problem,
            });
        }
    }
    Ok(all)
}

fn collect_indexes(
    modules: &[Box<dyn Module>],
    followers: &[Follower],
) -> Result<Vec<IndexKind>, RegistryError> {
    let mut all: Vec<IndexKind> = Vec::new();
    for module in modules {
        for index in module.indexes() {
            let name = index.name();
            let problem = if !is_name_of(module.name(), name) {
                WRONG_NAME
            } else if all.iter().any(|other| other.name() == name) {
                TWICE
            } else if followers.iter().any(|follower| follower.name() == name) {
                // Both would use the same place in the change log.
                "a follower has the same name"
            } else if !index.has_version() {
                "VERSION must be 1 or more"
            } else {
                all.push(index);
                continue;
            };
            return Err(RegistryError::WrongIndex {
                module: module.name(),
                index: name,
                problem,
            });
        }
    }
    Ok(all)
}

/// Takes the first module in the list whose needs are done, again and again. The order is therefore
/// the same at every start.
fn sort(mut waiting: Vec<Box<dyn Module>>) -> Result<Vec<Box<dyn Module>>, RegistryError> {
    let mut sorted = Vec::with_capacity(waiting.len());
    let mut done = HashSet::new();
    while !waiting.is_empty() {
        let next = waiting
            .iter()
            .position(|module| module.needs().iter().all(|name| done.contains(name)))
            .ok_or_else(|| RegistryError::Cycle(find_cycle(&waiting)))?;
        let module = waiting.remove(next);
        done.insert(module.name());
        sorted.push(module);
    }
    Ok(sorted)
}

/// Every waiting module needs another waiting module, so following them must come back to one
/// already seen. A module that only depends on the cycle is left out.
fn find_cycle(waiting: &[Box<dyn Module>]) -> Vec<&'static str> {
    let mut path: Vec<&'static str> = Vec::new();
    let mut current = waiting.first();
    while let Some(module) = current {
        if let Some(start) = path.iter().position(|name| *name == module.name()) {
            path.push(module.name());
            return path.split_off(start);
        }
        path.push(module.name());
        current = waiting
            .iter()
            .find(|other| module.needs().contains(&other.name()));
    }
    path
}

#[cfg(test)]
mod tests {
    use sqlx::migrate::{Migration, MigrationType, Migrator};
    use sqlx::{AssertSqlSafe, SqlSafeStr};

    use super::*;
    use crate::access::Permission;
    use crate::command::CommandError;

    struct Fake(&'static str, &'static [&'static str]);

    impl Module for Fake {
        fn name(&self) -> &'static str {
            self.0
        }
        fn needs(&self) -> &'static [&'static str] {
            self.1
        }
    }

    fn names(list: Vec<Fake>) -> Result<Vec<&'static str>, RegistryError> {
        let list = list.into_iter().map(|m| Box::new(m) as Box<dyn Module>);
        Registry::new(list.collect()).map(|r| r.modules().map(|m| m.name()).collect())
    }

    #[test]
    fn a_module_comes_after_what_it_needs() {
        let list = vec![
            Fake("order", &["cart", "stock"]),
            Fake("cart", &["catalog"]),
            Fake("stock", &["catalog"]),
            Fake("catalog", &[]),
        ];
        assert_eq!(names(list).unwrap(), ["catalog", "cart", "stock", "order"]);
    }

    #[test]
    fn the_list_decides_when_either_order_works() {
        let list = vec![Fake("b", &[]), Fake("a", &[]), Fake("c", &[])];
        assert_eq!(names(list).unwrap(), ["b", "a", "c"]);
    }

    #[test]
    fn an_empty_list_is_allowed() {
        assert_eq!(names(vec![]).unwrap(), Vec::<&str>::new());
    }

    #[test]
    fn bad_names_are_refused() {
        const LONG: &str = "a2345678901234567890123456789012345678901";
        assert_eq!(LONG.len(), 41);
        for name in [
            "",
            "Cart",
            "1cart",
            "_cart",
            "my-cart",
            "my cart",
            "a\"b",
            "é",
            "public",
            "pg_cart",
            "information_schema",
            "kernel",
            "admin",
            LONG,
        ] {
            let error = names(vec![Fake(name, &[])]).unwrap_err();
            assert_eq!(error, RegistryError::InvalidName(name.to_owned()));
        }
        // Words that PostgreSQL uses in SQL are fine, because the platform quotes names.
        for name in ["order", "user", "cart_2", &LONG[..40]] {
            assert!(names(vec![Fake(name, &[])]).is_ok(), "{name}");
        }
    }

    #[test]
    fn the_same_name_twice_is_refused() {
        let error = names(vec![Fake("cart", &[]), Fake("cart", &[])]).unwrap_err();
        assert_eq!(error, RegistryError::DuplicateName("cart"));
    }

    #[test]
    fn a_missing_module_is_named() {
        let error = names(vec![Fake("greeting", &["people"])]).unwrap_err();
        assert_eq!(
            error.to_string(),
            "module \"greeting\" needs module \"people\", which is not in the module list"
        );
    }

    #[test]
    fn a_cycle_is_named_without_the_modules_outside_it() {
        let list = vec![
            Fake("outside", &["a"]),
            Fake("a", &["fine", "b"]),
            Fake("b", &["a"]),
            Fake("fine", &[]),
        ];
        let error = names(list).unwrap_err();
        assert_eq!(
            error.to_string(),
            "these modules need each other: a -> b -> a"
        );
        let error = names(vec![Fake("a", &["a"])]).unwrap_err();
        assert_eq!(error, RegistryError::Cycle(vec!["a", "a"]));
    }

    #[test]
    fn a_change_without_a_transaction_is_refused() {
        struct Unsafe;
        impl Module for Unsafe {
            fn name(&self) -> &'static str {
                "cart"
            }
            fn migrations(&self) -> Option<Migrator> {
                let sql = AssertSqlSafe("SELECT 1").into_sql_str();
                let kind = MigrationType::Simple;
                let change = Migration::new(7, "x".into(), kind, sql, true);
                Some(Migrator::with_migrations(vec![change]))
            }
        }
        let error = Registry::new(vec![Box::new(Unsafe)]).err().unwrap();
        let expected = RegistryError::ChangeWithoutTransaction {
            module: "cart",
            change: 7,
        };
        assert_eq!(error, expected);
    }

    #[test]
    fn a_wrong_permission_is_named() {
        struct Shop(&'static [Permission]);
        impl Module for Shop {
            fn name(&self) -> &'static str {
                "shop"
            }
            fn permissions(&self) -> &'static [Permission] {
                self.0
            }
        }
        const EDIT: Permission = Permission::new("shop.edit", "Edit");
        const EMPTY: Permission = Permission::new("shop.view", " ");
        const WRONG: [&[Permission]; 6] = [
            &[Permission::new("edit", "x")],
            &[Permission::new("other.edit", "x")],
            &[Permission::new("shopedit", "x")],
            &[Permission::new("shop.", "x")],
            &[Permission::new("shop.Edit", "x")],
            &[Permission::new("shop.edit.all", "x")],
        ];
        let check = |list| Registry::new(vec![Box::new(Shop(list))]).map(|_| ());
        assert_eq!(check(&[EDIT]), Ok(()));
        for list in WRONG {
            let expected = RegistryError::InvalidPermission {
                module: "shop",
                permission: list[0].name(),
            };
            assert_eq!(check(list), Err(expected));
        }
        let twice = check(&[EDIT, EDIT]).unwrap_err();
        assert_eq!(
            twice.to_string(),
            "module \"shop\" declares the permission \"shop.edit\" twice"
        );
        let empty = check(&[EMPTY]).unwrap_err().to_string();
        assert!(empty.contains("\"shop.view\""), "{empty}");
    }

    #[test]
    fn a_wrong_kind_of_file_is_named() {
        use crate::file::{FileKind, FileType, MB};

        const EDIT: Permission = Permission::new("shop.edit", "Edit");
        const OTHER: Permission = Permission::new("other.edit", "Edit");
        const PNG: &[FileType] = &[FileType::Png];
        const GOOD: FileKind = FileKind::new("shop.photo", &EDIT, PNG, 1024 * MB);
        struct Shop(Vec<FileKind>);
        impl Module for Shop {
            fn name(&self) -> &'static str {
                "shop"
            }
            fn permissions(&self) -> &'static [Permission] {
                &[EDIT]
            }
            fn file_kinds(&self) -> Vec<Accept> {
                self.0.iter().copied().map(Accept::public).collect()
            }
        }
        let check = |kinds| match Registry::new(vec![Box::new(Shop(kinds))]) {
            Ok(registry) => registry.file_kinds().len().to_string(),
            Err(error) => error.to_string(),
        };
        assert_eq!(check(vec![GOOD]), "1");
        let new = |name, permission, types, largest| {
            vec![FileKind::new(name, permission, types, largest)]
        };
        let cases = [
            (new("photo", &EDIT, PNG, MB), "the name must be"),
            (new("other.photo", &EDIT, PNG, MB), "the name must be"),
            (new("shop.my/photo", &EDIT, PNG, MB), "the name must be"),
            (vec![GOOD, GOOD], "\"shop.photo\": it is listed twice"),
            (new("shop.photo", &EDIT, &[], MB), "accepts no type"),
            (new("shop.photo", &EDIT, PNG, 0), "largest size"),
            (new("shop.photo", &EDIT, PNG, 1024 * MB + 1), "largest size"),
            (new("shop.photo", &OTHER, PNG, MB), "no module declares"),
        ];
        for (kinds, expected) in cases {
            let message = check(kinds);
            assert!(message.contains(expected), "{message}");
        }
    }

    #[test]
    fn a_wrong_job_or_follower_is_named() {
        use std::time::Duration;

        use serde::{Deserialize, Serialize};

        use crate::access::Access;
        use crate::change::{Change, Follow};
        use crate::command::{Command, Database, Tx};
        use crate::job::{Job, Work};

        macro_rules! job {
            ($type:ident, $name:literal, $($rest:tt)*) => {
                #[derive(Serialize, Deserialize)]
                struct $type;
                impl Job for $type {
                    const NAME: &'static str = $name;
                    $($rest)*
                    async fn run(&self, _: &Work) -> Result<(), CommandError> {
                        Ok(())
                    }
                }
            };
        }
        job!(Good, "shop.good",);
        job!(Foreign, "other.good",);
        job!(
            NoTime,
            "shop.no_time",
            const LIMIT: Duration = Duration::ZERO;
        );
        job!(Never, "shop.never", const ATTEMPTS: u32 = 0;);
        job!(Nowhere, "shop.nowhere", const AT_ONCE: u32 = 0;);

        struct Nothing;
        impl Command for Nothing {
            const NAME: &'static str = "shop.nothing";
            const ACCESS: Access = Access::Public;
            type Output = ();
            async fn run(&self, _: &mut Tx) -> Result<(), CommandError> {
                Ok(())
            }
        }
        macro_rules! follower {
            ($type:ident, $name:literal) => {
                struct $type;
                impl Follow for $type {
                    const NAME: &'static str = $name;
                    const KINDS: &'static [&'static str] = &[];
                    type Update = Nothing;
                    fn update(_: &[Change]) -> Nothing {
                        Nothing
                    }
                    async fn build(_: &Database) -> Result<(), CommandError> {
                        Ok(())
                    }
                }
            };
        }
        follower!(Search, "shop.search");
        follower!(Lost, "search");

        struct Shop(Vec<JobKind>, Vec<Follower>);
        impl Module for Shop {
            fn name(&self) -> &'static str {
                "shop"
            }
            fn jobs(&self) -> Vec<JobKind> {
                self.0.clone()
            }
            fn followers(&self) -> Vec<Follower> {
                self.1.clone()
            }
        }
        let check = |jobs, followers| match Registry::new(vec![Box::new(Shop(jobs, followers))]) {
            Ok(registry) => format!("{:?} {:?}", registry.jobs(), registry.followers()),
            Err(error) => error.to_string(),
        };
        let good = || JobKind::of::<Good>();
        let search = || Follower::of::<Search>();
        assert_eq!(
            check(vec![good()], vec![search()]),
            "[JobKind(shop.good)] [Follower(shop.search)]"
        );
        let cases = [
            (
                vec![good(), good()],
                vec![],
                "\"shop.good\": it is listed twice",
            ),
            (vec![JobKind::of::<Foreign>()], vec![], "the name must be"),
            (vec![JobKind::of::<NoTime>()], vec![], "LIMIT"),
            (vec![JobKind::of::<Never>()], vec![], "ATTEMPTS"),
            (vec![JobKind::of::<Nowhere>()], vec![], "AT_ONCE"),
            (
                vec![],
                vec![search(), search()],
                "\"shop.search\": it is listed twice",
            ),
            (vec![], vec![Follower::of::<Lost>()], "the name must be"),
        ];
        for (jobs, followers, expected) in cases {
            let message = check(jobs, followers);
            assert!(message.contains(expected), "{message}");
        }
    }

    #[test]
    fn a_wrong_round_or_project_is_named() {
        use std::time::Duration;

        struct Shop(Vec<Round>, bool);
        impl Module for Shop {
            fn name(&self) -> &'static str {
                "shop"
            }
            fn rounds(&self) -> Vec<Round> {
                self.0.clone()
            }
            fn check(&self, registry: &Registry) -> Result<(), String> {
                assert_eq!(registry.modules().count(), 1);
                if self.1 {
                    Ok(())
                } else {
                    Err("it is closed".to_owned())
                }
            }
        }
        let check = |rounds, fits| match Registry::new(vec![Box::new(Shop(rounds, fits))]) {
            Ok(registry) => format!("{:?}", registry.rounds()),
            Err(error) => error.to_string(),
        };
        let round = |name, ms| Round::new(name, Duration::from_millis(ms), |_| async { Ok(()) });
        let good = || round("shop.look", 1000);
        assert_eq!(check(vec![good()], true), "[Round(shop.look)]");
        for (rounds, fits, expected) in [
            (vec![good(), good()], true, "listed twice"),
            (vec![round("other.look", 1000)], true, "other.look"),
            (vec![round("shop.look", 999)], true, "at least one second"),
            (vec![good()], false, "module \"shop\": it is closed"),
        ] {
            let message = check(rounds, fits);
            assert!(message.contains(expected), "{message}");
        }
    }

    #[test]
    fn a_wrong_index_is_named() {
        use crate::access::Access;
        use crate::change::{Change, Follow};
        use crate::command::{Command, Database, Tx};
        use crate::index::{Index, Slot};

        struct Nothing;
        impl Command for Nothing {
            const NAME: &'static str = "shop.nothing";
            const ACCESS: Access = Access::Public;
            type Output = ();
            async fn run(&self, _: &mut Tx) -> Result<(), CommandError> {
                Ok(())
            }
        }
        macro_rules! index {
            ($type:ident, $name:literal, $version:literal) => {
                struct $type;
                impl Index for $type {
                    const NAME: &'static str = $name;
                    const VERSION: i32 = $version;
                    const KINDS: &'static [&'static str] = &[];
                    type Write = Nothing;
                    type Empty = Nothing;
                    async fn records(
                        _: &Database,
                        _: i64,
                        _: i64,
                    ) -> Result<Vec<i64>, CommandError> {
                        Ok(vec![])
                    }
                    fn write(_: Slot, _: &[i64]) -> Nothing {
                        Nothing
                    }
                    fn empty(_: Slot) -> Nothing {
                        Nothing
                    }
                    fn tables(_: Slot) -> &'static [&'static str] {
                        &[]
                    }
                }
            };
        }
        index!(Search, "shop.search", 1);
        index!(Foreign, "other.search", 1);
        index!(NoVersion, "shop.none", 0);
        index!(Same, "shop.follower", 1);

        struct Follows;
        impl Follow for Follows {
            const NAME: &'static str = "shop.follower";
            const KINDS: &'static [&'static str] = &[];
            type Update = Nothing;
            fn update(_: &[Change]) -> Nothing {
                Nothing
            }
            async fn build(_: &Database) -> Result<(), CommandError> {
                Ok(())
            }
        }

        struct Shop(Vec<IndexKind>);
        impl Module for Shop {
            fn name(&self) -> &'static str {
                "shop"
            }
            fn followers(&self) -> Vec<Follower> {
                vec![Follower::of::<Follows>()]
            }
            fn indexes(&self) -> Vec<IndexKind> {
                self.0.clone()
            }
        }
        let check = |indexes| match Registry::new(vec![Box::new(Shop(indexes))]) {
            Ok(registry) => format!("{:?}", registry.indexes()),
            Err(error) => error.to_string(),
        };
        let search = IndexKind::of::<Search>;
        assert_eq!(check(vec![search()]), "[IndexKind(shop.search)]");
        let cases = [
            (
                vec![search(), search()],
                "\"shop.search\": it is listed twice",
            ),
            (vec![IndexKind::of::<Foreign>()], "the name must be"),
            (vec![IndexKind::of::<NoVersion>()], "VERSION"),
            (
                vec![IndexKind::of::<Same>()],
                "a follower has the same name",
            ),
        ];
        for (indexes, expected) in cases {
            let message = check(indexes);
            assert!(message.contains(expected), "{message}");
        }
    }

    #[test]
    fn a_wrong_service_or_replacement_is_named() {
        use crate::service::{Offer, Replacement, Service};

        trait Tax: Send + Sync {}
        trait Other: Send + Sync {}
        struct Own;
        impl Tax for Own {}
        impl Other for Own {}
        type Offers = fn() -> Vec<Offer>;
        type Replacements = fn() -> Vec<Replacement>;
        struct Shop(&'static str, Offers, Replacements);
        impl Module for Shop {
            fn name(&self) -> &'static str {
                self.0
            }
            fn services(&self) -> Vec<Offer> {
                (self.1)()
            }
            fn replacements(&self) -> Vec<Replacement> {
                (self.2)()
            }
        }
        const TAX: Service<dyn Tax> = Service::new("shop.tax", "Tax");
        const NEW: Service<dyn Tax> = Service::new("shop.new", "New tax");
        const fn named(name: &'static str) -> Service<dyn Tax> {
            Service::new(name, "Tax")
        }
        let check = |offers: Offers, replacements: &[Replacements]| {
            let mut modules: Vec<Box<dyn Module>> = vec![Box::new(Shop("shop", offers, Vec::new))];
            for (name, own) in ["one", "two", "three"].into_iter().zip(replacements) {
                modules.push(Box::new(Shop(name, Vec::new, *own)));
            }
            match Registry::new(modules) {
                Ok(registry) => format!("{:?}", registry.services()),
                Err(error) => error.to_string(),
            }
        };
        let good: Offers = || vec![TAX.offer(Arc::new(Own)), NEW.offer(Arc::new(Own))];
        let replaces: Replacements = || vec![TAX.replace(Arc::new(Own))];
        let both: Replacements = || vec![NEW.replace(Arc::new(Own)), TAX.replace(Arc::new(Own))];
        assert_eq!(check(good, &[]), "{\"shop.tax\": None, \"shop.new\": None}");
        assert_eq!(
            check(good, &[both]),
            "{\"shop.tax\": Some(\"one\"), \"shop.new\": Some(\"one\")}"
        );

        // All of them are named, in a line that says what to do.
        assert_eq!(
            check(good, &[replaces, both, replaces]),
            "the service \"shop.tax\" is replaced by more than one module: one, two, three. \
             Keep one of them"
        );
        let twice: Replacements = || vec![TAX.replace(Arc::new(Own)), TAX.replace(Arc::new(Own))];
        let message = check(good, &[twice]);
        assert!(
            message.contains("\"one\", replacement of \"shop.tax\": it is listed twice"),
            "{message}"
        );

        let offers: [(Offers, &str); 8] = [
            (
                || vec![named("tax").offer(Arc::new(Own))],
                "\"tax\": the name must be",
            ),
            (
                || vec![named("one.tax").offer(Arc::new(Own))],
                "\"one.tax\": the name must be",
            ),
            (
                || vec![named("shop.Tax").offer(Arc::new(Own))],
                "the name must be",
            ),
            (
                || vec![TAX.offer(Arc::new(Own)), TAX.offer(Arc::new(Own))],
                "\"shop.tax\": it is listed twice",
            ),
            (
                || vec![Service::<dyn Tax>::new("shop.tax", " ").offer(Arc::new(Own))],
                "description is empty",
            ),
            (
                || vec![TAX.replaced_by("shop.new").offer(Arc::new(Own))],
                "no other service",
            ),
            (
                || vec![TAX.replaced_by("shop.tax").offer(Arc::new(Own))],
                "no other service",
            ),
            (
                || {
                    vec![
                        TAX.replaced_by("shop.new").offer(Arc::new(Own)),
                        NEW.offer(Arc::new(Own)),
                    ]
                },
                "{\"shop.tax\": None",
            ),
        ];
        for (offers, expected) in offers {
            let message = check(offers, &[]);
            assert!(message.contains(expected), "{message}");
        }
        let message = check(Vec::new, &[replaces]);
        assert!(
            message.contains("\"one\", replacement of \"shop.tax\": no module in the list offers"),
            "{message}"
        );
        let wrong: Replacements =
            || vec![Service::<dyn Other>::new("shop.tax", "Tax").replace(Arc::new(Own))];
        let message = check(good, &[wrong]);
        assert!(
            message.contains("\"one\", replacement of \"shop.tax\": it is for another trait"),
            "{message}"
        );
    }

    #[test]
    fn a_wrong_place_or_hook_is_named() {
        use crate::hook::{AdjustPlace, CheckPlace, Checking, Hook};

        type Places = fn() -> Vec<Place>;
        type Hooks = fn() -> Vec<Hook>;
        struct Shop(&'static str, Places, Hooks);
        impl Module for Shop {
            fn name(&self) -> &'static str {
                self.0
            }
            fn places(&self) -> Vec<Place> {
                (self.1)()
            }
            fn hooks(&self) -> Vec<Hook> {
                (self.2)()
            }
        }
        const SAVE: CheckPlace<u8> = CheckPlace::new("shop.save", "Before it is saved");
        const PRICE: AdjustPlace<u8, u8> = AdjustPlace::new("shop.price", "A price", |_, _| true);
        async fn allow<I>(_: Checking<'_, I>) -> Result<(), CommandError> {
            Ok(())
        }
        fn both() -> Vec<Place> {
            vec![SAVE.into(), PRICE.into()]
        }
        let check = |places: Places, hooks: Hooks| {
            let other = Shop("other", Vec::new, hooks);
            let shop = Shop("shop", places, Vec::new);
            let error = Registry::new(vec![Box::new(other), Box::new(shop)]).err();
            error.map(|error| error.to_string()).unwrap_or_default()
        };
        // The compiler accepts a constant of another type, so the start must notice it.
        let good: Hooks = || {
            let price = |_: &u8, price| Ok(price);
            vec![Hook::check(&SAVE, allow), Hook::adjust(&PRICE, price)]
        };
        assert_eq!(check(both, good), "");
        assert!(check(Vec::new, good).contains("\"other\" has a hook at the place \"shop.save\""));
        let cases: [(Places, Hooks, &str); 8] = [
            (
                || vec![CheckPlace::<u8>::new("save", "x").into()],
                Vec::new,
                "the name must be \"shop.\"",
            ),
            (
                || vec![CheckPlace::<u8>::new("other.save", "x").into()],
                Vec::new,
                "the name must be \"shop.\"",
            ),
            (
                || vec![SAVE.into(), SAVE.into()],
                Vec::new,
                "lists the place \"shop.save\" twice",
            ),
            (
                || vec![CheckPlace::<u8>::new("shop.save", " ").into()],
                Vec::new,
                "the description is empty",
            ),
            (
                || vec![SAVE.replaced_by("shop.other").into()],
                Vec::new,
                "replaced by \"shop.other\"",
            ),
            (
                || vec![SAVE.replaced_by("shop.save").into()],
                Vec::new,
                "replaced by \"shop.save\"",
            ),
            (
                both,
                || {
                    let wrong = CheckPlace::<u16>::new("shop.save", "x");
                    vec![Hook::check(&wrong, allow)]
                },
                "but for other types",
            ),
            (
                both,
                || {
                    let wrong = CheckPlace::<u8>::new("shop.price", "x");
                    vec![Hook::check(&wrong, allow)]
                },
                "but for other types",
            ),
        ];
        for (places, hooks, expected) in cases {
            let message = check(places, hooks);
            assert!(message.contains(expected), "{message}");
        }
        assert_eq!(
            check(
                || vec![SAVE.replaced_by("shop.price").into(), PRICE.into()],
                good
            ),
            ""
        );
    }
}
