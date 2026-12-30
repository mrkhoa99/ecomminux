# Research: Skills for changing the admin

- **Form**: a folder with `SKILL.md`, which has a name and a description at the top. Several tools read this. Only the agent is for Claude Code, and other tools use the skill `ecomminux-admin-review`.
- **Found while writing**: the tests of a module had to be in `admin/tests`, so a shop had to change a folder of the platform. They have a place of their own now.
- **Decided while writing**: Rust and TypeScript are not mixed. The pages of modules moved to `admin/modules` first.

## Checks

- 10 tests: every file, command, heading and rule that a skill names is there; each kind of place has an example that is built; the agent can only read; the command renews, keeps changes and removes only what is ours.
- 7 deliberate mistakes are noticed.
- The test in the guide was run as it is written there.

## Not measured yet

SC-001 and SC-002 need an AI tool, and about 70 runs that cost money. [measure.md](measure.md) says how. **Until then, nobody knows how much the skills help or how
much the agent finds.** So the map says `building`.
