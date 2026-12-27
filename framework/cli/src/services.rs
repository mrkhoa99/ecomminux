use std::io::{self, Write};

use ecomminux_kernel::service::Services;

/// Prints every service, and which module replaces it.
pub(crate) fn print(services: &Services, out: &mut impl Write) -> io::Result<()> {
    for service in services.iter() {
        writeln!(out, "{}: {}", service.name(), service.description())?;
        if let Some(new) = service.replaced_by() {
            writeln!(out, "  will end, use {new}")?;
        }
        match service.replacement() {
            Some(module) => writeln!(out, "  replaced by {module}")?,
            None => writeln!(out, "  not replaced")?,
        }
    }
    Ok(())
}

/// Writes the replaced services to the log, and which modules must change before a service ends.
pub(crate) fn tell(services: &Services) {
    for service in services.iter() {
        let name = service.name();
        if let Some(module) = service.replacement() {
            tracing::info!(service = name, module, "a service is replaced");
            if let Some(new) = service.replaced_by() {
                tracing::warn!(module, service = name, new, "a replaced service will end");
            }
        }
    }
}
