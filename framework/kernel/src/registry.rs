use std::collections::HashSet;

use crate::Module;
use crate::api::{Endpoint, kernel_endpoints};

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
}

/// The checked module list. Each module comes after the modules it needs.
pub struct Registry(Vec<Box<dyn Module>>);

impl Registry {
    pub fn new(modules: Vec<Box<dyn Module>>) -> Result<Self, RegistryError> {
        check_names(&modules)?;
        check_needs(&modules)?;
        check_changes(&modules)?;
        check_permissions(&modules)?;
        sort(modules).map(Self)
    }

    /// The endpoints of every module, each with the name of the module. The kernel has some too.
    pub fn endpoints(&self) -> Vec<(&'static str, Endpoint)> {
        let own = |module: &dyn Module| {
            let name = module.name();
            module.endpoints().into_iter().map(move |e| (name, e))
        };
        let kernel = kernel_endpoints().into_iter().map(|e| ("kernel", e));
        kernel.chain(self.modules().flat_map(own)).collect()
    }

    pub fn modules(&self) -> impl Iterator<Item = &dyn Module> {
        self.0.iter().map(|module| &**module)
    }
}

fn check_names(modules: &[Box<dyn Module>]) -> Result<(), RegistryError> {
    let mut seen = HashSet::new();
    for module in modules {
        let name = module.name();
        if !is_valid_name(name) {
            return Err(RegistryError::InvalidName(name.to_owned()));
        }
        if !seen.insert(name) {
            return Err(RegistryError::DuplicateName(name));
        }
    }
    Ok(())
}

/// Names become part of SQL text, so this is also a security check.
fn is_valid_name(name: &str) -> bool {
    is_word(name)
        && !name.starts_with("pg_")
        && !["public", "information_schema", "kernel"].contains(&name)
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
            let right = permission
                .strip_prefix(name)
                .and_then(|rest| rest.strip_prefix('.'));
            if !right.is_some_and(is_word) {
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
}
