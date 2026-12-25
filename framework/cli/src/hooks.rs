use std::io::{self, Write};

use ecomminux_kernel::hook::Hooks;

/// Prints every place with its hooks, in the order in which they run.
pub(crate) fn print(hooks: &Hooks, out: &mut impl Write) -> io::Result<()> {
    for entry in hooks.iter() {
        let place = entry.place();
        let (name, kind, description) = (place.name(), place.kind(), place.description());
        writeln!(out, "{name} ({kind}): {description}")?;
        if let Some(new) = place.replaced_by() {
            writeln!(out, "  will end, use {new}")?;
        }
        for (number, module) in entry.modules().enumerate() {
            writeln!(out, "  {}. {module}", number + 1)?;
        }
        if entry.modules().next().is_none() {
            writeln!(out, "  no hooks")?;
        }
    }
    Ok(())
}

/// Tells the operator which modules must change before a place ends.
pub(crate) fn warn(hooks: &Hooks) {
    for entry in hooks.iter() {
        if let Some(new) = entry.place().replaced_by() {
            for module in entry.modules() {
                let place = entry.place().name();
                tracing::warn!(module, place, new, "a hook is at a place that will end");
            }
        }
    }
}
