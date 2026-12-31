# Plan: Agents for staff and shoppers

- A server of its own in `agents/`, in TypeScript, as a client of the API like any other. The Rust program knows nothing of it.
- **Claude Haiku 5.5** over the official SDK, `@anthropic-ai/sdk` (new dependency: it streams, retries and has the types). `AGENT_MODEL` changes the model.
- The loop with the tools is our own, because it runs them one after the other, and removes a question that got no answer.
- The model names a result, and the page shows this result as the shop gave it.
- The page for staff is `admin/assistant`. A shop adds it with `ADMIN_MODULES=assistant`.
- **TinyASR** makes text of speech, in WebAssembly in a worker of the browser. It has no other dependencies. `npm run voice` gets one exact version and checks its hashes, so that 36 MB are not in the repository.
- The worker has a security policy of its own, so the one of the admin does not have to allow WebAssembly.
- `AGENT_SCRIPT=1` uses prepared sentences with the real tools, for tests and previews.

**Constitution**: the same API and permissions for people and agents, limits in code, and the shop works without AI.

**Not done yet**: limits for one shopper (visitors are free to make), conversations that several servers share, and a measurement of how good the real answers are.
