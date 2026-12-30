# Research: Skills for a new admin UI

## Found while it was built

- **A copy of the example did not build** outside of `admin/`, because TypeScript found the types of React twice. Copying it by hand showed this. `own-app.tsconfig.json` names one place for them.
- **A label without spaces ran out of its box** in the forms of the admin. `npm run look` found it with long texts. It is corrected.
- **`npm run dev` listened only on `::1`** on a Mac, and the guide says `127.0.0.1`. Both apps now use the address of the guide.
- **Two apps in one test shop** changed the same setting at once. The tests of the second app now run after the first, and send the version of the setting.

## Decided

- **No skills for Vite, TanStack or Next.js.** TanStack Router and Table have instructions in their own packages, for exactly the installed version, and the guide points
  to them. The admin does not use Next.js. The storefront gets what Next.js itself gives, in its own spec.
- **The agent can run commands**, other than the one of W4, because it must open a browser. Claude Code cannot limit the tool `Bash` to one command in the head of an agent, so code is asked before each one.

## Checks

- 62 tests in Chrome with a real shop, and 33 others. All 9 tests for signing in pass with our admin and with the example.
- `npm run look` finds 10 of 10 known mistakes on test pages, and says nothing about 6 good pages.
- 10 deliberate mistakes are noticed, such as a session that ends without a question, a page without its permission check, and an agent that may run every command.
- The example was copied to `apps/warehouse` as in the guide, built, started and looked at.

## Not measured yet

What the **agent** finds, such as things that only a person sees in a picture, and how much the skills help. See [measure.md](measure.md). It was also not tried yet that Claude Code really asks
`look-only.ts` before each command. A test runs the line from the head of the agent by itself. So the map says `building`.
