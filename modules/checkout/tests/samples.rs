//! Orders of earlier versions still give the same result. Never change the files: if one of them fails, the change of the
//! calculation needs a new version of the record, and the old code must stay for the old one.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

use checkout::api::Calculation;
use serde_json::{Value, json};

#[test]
fn old_records_give_the_same_result() {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/samples");
    let mut count = 0;
    for file in std::fs::read_dir(folder).unwrap() {
        let path = file.unwrap().path();
        let text = std::fs::read_to_string(&path).unwrap();
        let sample: Value = serde_json::from_str(&text).unwrap();
        let record: Calculation = serde_json::from_value(sample["record"].clone()).unwrap();
        assert_eq!(json!(record.again().unwrap()), sample["result"], "{path:?}");
        // Saving it once more loses nothing.
        assert_eq!(json!(record), sample["record"], "{path:?}");
        count += 1;
    }
    assert!(count >= 3, "{count}");
}
