# Plan: Basic admin

- **React, TypeScript, Vite and TanStack**, as decided by the user. Router, Query, Table and Form are used now. Virtual comes with the first long list (W3).
- **No library for components.** The browser has dialogs, choices and checkboxes that work with the keyboard and a screen reader. One style file has the look, with light and dark colours.
- **No request of its own in the backend.** The client of F21 is used through one file, `src/shop.ts`.
- **The sign-in ends inside the page.** A dialog asks for the password, and the page behind it stays. So no text is lost, and the address stays too.
- **The session is in `localStorage`.** With `sessionStorage`, each new tab would need a sign-in with a code. Both can be read by a script on the page, so what protects them is the content security policy. A cookie that scripts cannot read is safer, but the API would need protection against requests from other websites. It can come later without a change of the pages.
- **The licences of the libraries** are written to `licences.txt` when the admin is built. All of them are MIT.
- **Docker**: nginx gives out the files and passes `/v1` on, without rights of an administrator. The image is made in the `Dockerfile` of the shop, because it needs the description of exactly this shop. Vite stays for daily work.
- `uqr` draws the picture for the phone, because its secret must not go to another company.

**Constitution**: the admin is a client (V: one path for people and agents). The new libraries are justified above. One spec, one part of the platform.
