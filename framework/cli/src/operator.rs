//! The commands that modules add for operators.

use clap::{Arg, ArgMatches, Args, Command};
use ecomminux_kernel::Module;
use ecomminux_kernel::operator::{Given, OperatorCommand};

use crate::config::DatabaseArgs;

/// A mistake in a module, found at each start of the program.
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
#[error("module \"{module}\", command for operators \"{command}\": {problem}")]
pub(crate) struct WrongCommand {
    module: &'static str,
    command: &'static str,
    problem: &'static str,
}

/// The commands of all modules. `own` has those of the program itself.
pub(crate) fn collect(
    modules: &[Box<dyn Module>],
    own: &Command,
) -> Result<Vec<OperatorCommand>, WrongCommand> {
    let mut all: Vec<OperatorCommand> = Vec::new();
    for module in modules {
        for command in module.operator_commands() {
            let name = command.name();
            let is_own = name == "help" || own.find_subcommand(name).is_some();
            let problem = if !is_name(name) {
                Some("the name needs lowercase letters, digits or hyphens, and a letter first")
            } else if is_own {
                Some("the program itself has a command with this name")
            } else if all.iter().any(|other| other.name() == name) {
                Some("there are two commands with this name")
            } else if command.description().trim().is_empty() {
                Some("the description is empty")
            } else {
                problem_of_options(&command, own)
            };
            if let Some(problem) = problem {
                return Err(WrongCommand {
                    module: module.name(),
                    command: name,
                    problem,
                });
            }
            all.push(command);
        }
    }
    Ok(all)
}

fn problem_of_options(command: &OperatorCommand, own: &Command) -> Option<&'static str> {
    let database = DatabaseArgs::augment_args(Command::new("database"));
    let is_own = |name: &str| {
        let mut all = database.get_arguments().chain(own.get_arguments());
        name == "help" || all.any(|option| option.get_long() == Some(name))
    };
    let options = command.options();
    options.iter().enumerate().find_map(|(place, option)| {
        let name = option.name();
        if !is_name(name) {
            Some("an option needs lowercase letters, digits or hyphens, and a letter first")
        } else if is_own(name) {
            Some("an option has the name of one that every command has")
        } else if options[..place].iter().any(|other| other.name() == name) {
            Some("two options have the same name")
        } else if option.description().trim().is_empty() {
            Some("the description of an option is empty")
        } else if option.is_needed() && option.default_value().is_some() {
            Some("an option that must be given has a default")
        } else if option
            .default_value()
            .is_some_and(|v| option.check(v).is_err())
        {
            Some("the default of an option is not allowed by its own check")
        } else {
            None
        }
    })
}

fn is_name(name: &str) -> bool {
    let is_allowed = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
    name.starts_with(|c: char| c.is_ascii_lowercase()) && name.chars().all(is_allowed)
}

/// How clap reads the command and shows its help.
pub(crate) fn for_clap(command: &OperatorCommand) -> Command {
    let mut shown = Command::new(command.name()).about(command.description());
    for option in command.options() {
        let checked = *option;
        let arg = Arg::new(option.name())
            .long(option.name())
            .help(option.description())
            .default_value(option.default_value())
            .required(option.is_needed())
            .value_parser(move |text: &str| checked.check(text).map(|()| text.to_owned()));
        shown = shown.arg(arg);
    }
    DatabaseArgs::augment_args(shown)
}

pub(crate) fn given(command: &OperatorCommand, matches: &ArgMatches) -> Given {
    let options = command.options().iter();
    let value = |name| Some((name, matches.get_one::<String>(name)?.clone()));
    options.filter_map(|option| value(option.name())).collect()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

    use clap::CommandFactory;
    use ecomminux_kernel::operator::OperatorOption;

    use super::*;
    use crate::config::Cli;

    type Commands = fn() -> Vec<OperatorCommand>;

    struct Sample(&'static str, Commands);

    impl Module for Sample {
        fn name(&self) -> &'static str {
            self.0
        }
        fn operator_commands(&self) -> Vec<OperatorCommand> {
            (self.1)()
        }
    }

    fn command(name: &'static str, description: &'static str) -> OperatorCommand {
        OperatorCommand::new(name, description, async |_, _| Ok(String::new()))
    }

    fn with(options: &[OperatorOption]) -> Vec<OperatorCommand> {
        let start = command("count", "Count");
        vec![options.iter().fold(start, |all, one| all.option(*one))]
    }

    const SIZE: OperatorOption = OperatorOption::new("size", "How big").checked(|text| {
        if text == "0" {
            Err("too small")
        } else {
            Ok(())
        }
    });

    #[test]
    fn a_wrong_command_stops_the_start() {
        let own = Cli::command();
        let check = |list: Commands| {
            let modules: Vec<Box<dyn Module>> = vec![Box::new(Sample("shop", list))];
            let commands = collect(&modules, &own).map_err(|wrong| wrong.problem)?;
            Ok::<_, &str>(commands.len())
        };
        assert_eq!(check(Vec::new), Ok(0));
        assert_eq!(check(|| with(&[SIZE.default("5")])), Ok(1));
        let two: Commands = || vec![command("a-1", "A"), command("b", "B")];
        assert_eq!(check(two), Ok(2));
        let wrong: [(Commands, &str); 15] = [
            (|| vec![command("", "A")], "the name needs"),
            (|| vec![command("Count", "A")], "the name needs"),
            (|| vec![command("--count", "A")], "the name needs"),
            (|| vec![command("run", "A")], "the program itself"),
            (|| vec![command("new-key", "A")], "the program itself"),
            (|| vec![command("help", "A")], "the program itself"),
            (|| vec![command("a", " ")], "the description is empty"),
            (
                || vec![command("a", "A"), command("a", "B")],
                "there are two",
            ),
            (|| with(&[SIZE, SIZE]), "two options"),
            (
                || with(&[OperatorOption::new("database-url", "A")]),
                "an option has the name",
            ),
            (
                || with(&[OperatorOption::new("log-format", "A")]),
                "an option has the name",
            ),
            (
                || with(&[OperatorOption::new("a b", "A")]),
                "an option needs",
            ),
            (|| with(&[SIZE.default("0")]), "the default"),
            (
                || with(&[SIZE.default("5").needed()]),
                "an option that must be given",
            ),
            (
                || with(&[OperatorOption::new("a", "")]),
                "the description of an option",
            ),
        ];
        for (list, problem) in wrong {
            let found = check(list).unwrap_err();
            assert!(found.starts_with(problem), "{found}");
        }
    }

    #[test]
    fn two_modules_with_the_same_command_stop_the_start() {
        let list: Commands = || vec![command("count", "Count")];
        let modules: Vec<Box<dyn Module>> =
            vec![Box::new(Sample("one", list)), Box::new(Sample("two", list))];
        let wrong = collect(&modules, &Cli::command()).unwrap_err();
        assert_eq!((wrong.module, wrong.command), ("two", "count"));
    }

    #[test]
    fn a_command_gets_its_options_and_defaults() {
        let other = OperatorOption::new("other", "Not given");
        let command = with(&[SIZE.default("5"), other]).remove(0);
        let read = |args: &[&'static str]| {
            let start = ["count", "--database-url", "postgres://localhost/shop"];
            let args = start.iter().chain(args);
            let matches = for_clap(&command).try_get_matches_from(args)?;
            let given = given(&command, &matches);
            let get = |name| given.get(name).map(str::to_owned);
            Ok::<_, clap::Error>((get("size"), get("other")))
        };
        assert_eq!(read(&[]).unwrap(), (Some("5".into()), None));
        assert_eq!(read(&["--size", "7"]).unwrap(), (Some("7".into()), None));
        let error = read(&["--size", "0"]).unwrap_err().to_string();
        assert!(error.contains("too small"), "{error}");
    }

    #[test]
    fn an_option_that_must_be_given_is_asked_for() {
        let command = with(&[SIZE.needed()]).remove(0);
        let start = ["count", "--database-url", "postgres://localhost/shop"];
        let error = for_clap(&command).try_get_matches_from(start);
        let error = error.unwrap_err().to_string();
        assert!(error.contains("--size"), "{error}");
        let with_size = start.iter().chain(&["--size", "7"]);
        assert!(for_clap(&command).try_get_matches_from(with_size).is_ok());
    }
}
