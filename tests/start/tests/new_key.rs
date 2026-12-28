//! What an operator does with the keys that encrypt passwords.

use std::process::{Command, Output};

fn run(command: &str, keys: &str) -> Output {
    Command::new(env!("CARGO_BIN_EXE_start-tests"))
        .arg(command)
        .env_remove("DATABASE_URL")
        .env("ECOMMINUX_ENCRYPTION_KEYS", keys)
        .output()
        .unwrap()
}

#[test]
fn a_new_key_is_different_each_time_and_works() {
    // Also if the old one is wrong.
    let keys = [(); 2].map(|()| {
        let output = run("new-key", "wrong");
        assert!(output.status.success());
        String::from_utf8(output.stdout).unwrap()
    });
    assert_ne!(keys[0], keys[1]);
    let both = format!("{}, {}", keys[0].trim(), keys[1].trim());
    assert!(run("services", &both).status.success());
}

#[test]
fn a_wrong_key_stops_the_program_and_is_not_shown() {
    let output = run("services", "a-wrong-key");
    assert_eq!(output.status.code(), Some(2));
    let error = String::from_utf8(output.stderr).unwrap();
    assert!(error.contains("ECOMMINUX_ENCRYPTION_KEYS") && !error.contains("a-wrong-key"));
}
