//! The number of an order for people, such as `K7M-2QX-94T`.

use ecomminux_kernel::command::CommandError;

/// Without vowels, so that no words appear, and without symbols that look alike.
const SYMBOLS: &[u8; 24] = b"234679BCDFGHJKLMNPQRTVWX";

const LENGTH: usize = 9;

/// A new one, as it is saved. Another order can have it already, but that is very rare.
pub(crate) fn new() -> Result<String, CommandError> {
    let mut number = String::with_capacity(LENGTH);
    while number.len() < LENGTH {
        let mut random = [0; 16];
        getrandom::fill(&mut random)
            .map_err(|_| CommandError::internal("the system gives no random numbers"))?;
        // 240 is ten times 24. With the numbers above it, some symbols would come more often.
        let symbols = random.iter().filter(|byte| **byte < 240);
        let symbols = symbols.map(|byte| char::from(SYMBOLS[usize::from(byte % 24)]));
        number.extend(symbols.take(LENGTH - number.len()));
    }
    Ok(number)
}

/// As it is saved: a buyer can type small letters, and leave out the hyphens.
pub(crate) fn read(text: &str) -> String {
    let symbols = text.chars().filter(|symbol| !matches!(symbol, '-' | ' '));
    symbols.map(|symbol| symbol.to_ascii_uppercase()).collect()
}

/// For people.
pub(crate) fn show(number: &str) -> String {
    let symbols: Vec<_> = number.chars().collect();
    let parts = symbols.chunks(3).map(String::from_iter);
    parts.collect::<Vec<_>>().join("-")
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn numbers_are_different_and_easy_to_read() {
        let numbers: HashSet<_> = (0..10_000).map(|_| new().unwrap_or_default()).collect();
        assert_eq!(numbers.len(), 10_000);
        let used: HashSet<_> = numbers.iter().flat_map(|number| number.bytes()).collect();
        assert_eq!(used, SYMBOLS.iter().copied().collect());
        for number in &numbers {
            assert_eq!(number.len(), LENGTH);
            assert_eq!(read(&show(number).to_lowercase()), *number);
        }
        assert_eq!(show("K7M2QX94T"), "K7M-2QX-94T");
        assert_eq!(read(" k7m 2qx-94t"), "K7M2QX94T");
    }
}
