# Plan: Places for modules in the admin

- *Changed on 2026-12-31: the folders are `admin/modules/<name>/` now, so that Rust and TypeScript are not mixed.*
- **One file for each module**, `modules/<name>/admin/index.ts`, with only data and types. The build reads it with Node, so it can check it and name the module.
- **The list of modules is `shop/Cargo.toml`**, as for Rust. So a module that is taken out is gone from the admin too.
- **Types of places** are added to one interface, `Places`. TypeScript then knows for each place what a part gets. The check of the build says the same in words that are easier to read.
- **`@ecomminux/admin` is `admin/src/kit.ts`**, with the version of `admin/package.json`. The libraries come from the admin, so there is only one React.
- **Fields of a part are saved by the module**, after the page. One request for both would need the page to know all modules.
- **The list of staff moves to `modules/access/admin`.** So our own modules use the same way from the beginning. Its address is `/access/staff` now.
- Loading parts while the admin runs, moving panels by staff, and libraries of a module are not possible.

**Constitution**: the admin stays a client of the API. Modules do not import from each other; they know only names of places.
