//! The operator helps staff whose phone or key is lost. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

use std::process::Command;

use ecomminux_kernel::Registry;
use ecomminux_kernel::command::Database;
use ecomminux_kernel::encryption::new_key;
use sqlx::ConnectOptions;
use sqlx::postgres::PgPool;

/// Gives the text and the error.
fn run(db: &PgPool, keys: &str, args: &[&str]) -> (bool, String, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_ecomminux"))
        .args(args)
        .env("DATABASE_URL", db.connect_options().to_url_lossy().as_str())
        .env("ECOMMINUX_ENCRYPTION_KEYS", keys)
        .output()
        .unwrap();
    let text = |bytes| String::from_utf8(bytes).unwrap();
    (
        output.status.success(),
        text(output.stdout),
        text(output.stderr),
    )
}

#[sqlx::test(migrations = false)]
async fn an_operator_encrypts_phones_again_and_removes_one(db: PgPool) {
    let (old, new) = (new_key().unwrap(), new_key().unwrap());
    let email = "olga@example.com";
    let add = ["add-owner", "--name", "Olga", "--email", email];
    let added = run(&db, &old, &add);
    assert!(added.0, "{}", added.2);

    let registry = Registry::new(Vec::new()).unwrap();
    let registry = registry.with_encryption_keys(&old).unwrap();
    let database = Database::new((*db.connect_options()).clone(), &registry);
    let sealed = database
        .encryption()
        .encrypt("second_step.phone:1", "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ");
    let sql = "INSERT INTO second_step.phone (staff_id, secret) VALUES (1, $1)";
    let save = sqlx::query(sql).bind(sealed.unwrap());
    save.execute(&db).await.unwrap();

    let encrypt = ["encrypt-phones"];
    // Without the old key, nothing is changed.
    let failed = run(&db, &new, &encrypt);
    assert!(!failed.0 && failed.2.contains("ECOMMINUX_ENCRYPTION_KEYS"));
    let both = format!("{new},{old}");
    for count in ["1", "0"] {
        let done = run(&db, &both, &encrypt);
        assert_eq!(done.1, format!("{count} phones had another key\n"));
    }
    let done = run(&db, &new, &encrypt);
    assert_eq!(done.1, "0 phones had another key\n", "{}", done.2);

    let sql = "SELECT secret FROM second_step.phone";
    let sealed: Vec<u8> = sqlx::query_scalar(sql).fetch_one(&db).await.unwrap();
    let registry = Registry::new(Vec::new()).unwrap();
    let registry = registry.with_encryption_keys(&new).unwrap();
    let database = Database::new((*db.connect_options()).clone(), &registry);
    let secret = database
        .encryption()
        .decrypt("second_step.phone:1", &sealed);
    assert_eq!(secret.unwrap(), "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ");

    // It also works if every key is lost.
    let remove = ["remove-phone", "--email", " Olga@example.com"];
    let removed = run(&db, "", &remove);
    assert_eq!(removed.1, "The phone was removed\n", "{}", removed.2);
    let sql = "SELECT count(*) FROM second_step.phone WHERE secret IS NOT NULL";
    let left: i64 = sqlx::query_scalar(sql).fetch_one(&db).await.unwrap();
    assert_eq!(left, 0);
    assert!(run(&db, "", &remove).2.contains("phone not found"));
    let unknown = ["remove-phone", "--email", "ben@example.com"];
    assert!(run(&db, "", &unknown).2.contains("staff member not found"));
}
