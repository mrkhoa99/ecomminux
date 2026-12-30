# Plan: Skills for changing the admin

- **`admin/skills`** has five skills and one agent, as plain text files. They belong to the version of the admin.
- **They are short and point to the guide** `admin-pages.md`. Rules are only there. The review uses the same words, and a test compares them.
- **`npm run skills`** (`admin/skills.ts`) puts them into `.claude/skills` and `.agents/skills`, because AI tools look in different folders. It is a
  command of the admin, not of the program `ecomminux`, so it needs no Rust.
- **What was put there is in a list** with a checksum of each file. So a change of the shop can be seen, and is never written over.
- **The agent has only tools that read.** It cannot run commands, so somebody gives it the names of the changed files.
- **The examples are the example module and our own pages.** They are built and tested with each change already.
- **Tests of a module are in its own folder,** `admin/modules/<name>/tests`. The tests of the catalog move there and are the example.

**Constitution**: principle V. Nothing in the shop needs an AI tool, and permissions are still checked by the API.
