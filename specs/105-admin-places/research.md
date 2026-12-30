# Research: Places for modules in the admin

- TypeScript merges `declare module "@ecomminux/admin"` with an interface that comes through `export *`.
- React shows a mistake in a part at the nearest boundary, so each part has its own.
- Playwright changes how files are imported. The admin with the test modules is built in its own process for this reason.

## Checks

- 7 new tests in Chrome use an admin with the example module and one with mistakes, and 6 new tests look at the check of the build.
- The first tests found a mistake: added modules were not sorted by name.
- 20 modules with a page each make the first page 0.8 kB larger (limit: 10 kB).
- The page of the example has 24 lines (limit: 50), and its panel 12 (limit: 20).
- 4 deliberate mistakes were noticed: a part without a look at its permission, a broken part without a boundary, a part that is not saved and nobody is told, and a wrong name of a place.
