use serde::Serialize;

use super::CommandError;

/// One invalid field. It must not contain the value, because values can be personal data.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Problem {
    /// The field, such as `name` or `lines[2].quantity`.
    pub field: String,
    /// A stable word for programs, such as `required`.
    pub code: &'static str,
    /// A sentence for people.
    pub message: String,
}

/// Every invalid field that a command found.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct Problems(Vec<Problem>);

impl Problems {
    pub fn add(
        &mut self,
        field: impl Into<String>,
        code: &'static str,
        message: impl Into<String>,
    ) {
        self.0.push(Problem {
            field: field.into(),
            code,
            message: message.into(),
        });
    }

    /// Adds a problem when `valid` is false.
    pub fn check(&mut self, valid: bool, field: &str, code: &'static str, message: &str) {
        if !valid {
            self.add(field, code, message);
        }
    }

    pub(crate) fn append(&mut self, mut more: Self) {
        self.0.append(&mut more.0);
    }

    pub fn iter(&self) -> impl Iterator<Item = &Problem> {
        self.0.iter()
    }

    /// For a command that finds problems only in [`run`](super::Command::run).
    pub fn into_result(self) -> Result<(), CommandError> {
        if self.0.is_empty() {
            Ok(())
        } else {
            Err(CommandError::Invalid(self))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_problem_is_reported() {
        let mut problems = Problems::default();
        problems.check(true, "id", "required", "Choose a product");
        assert_eq!(problems.clone().into_result(), Ok(()));
        problems.check(false, "name", "required", "Enter a name");
        problems.add("lines[2].quantity", "too_small", "Enter 1 or more");
        let fields: Vec<_> = problems.iter().map(|p| p.field.as_str()).collect();
        assert_eq!(fields, ["name", "lines[2].quantity"]);
        let error = problems.clone().into_result().unwrap_err();
        assert_eq!(error, CommandError::Invalid(problems));
    }
}
