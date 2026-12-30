# Plan: Products in the admin

- **`product/draft.ts`** has what staff write, and makes the request from it, with only the changes. It has no React, and most rules are tested there.
- **Options and values have keys of their own on the page.** So a value can get a new name, and the variants keep it.
- **Problems of the API** name a line of the request. They are moved to the line on the page, because only changed variants are sent.
- **Texts, options, variants and attributes** are one form with one button. The state and the images are saved at once, with requests of their own.
- **One table for up to 1,000 variants** draws only what can be seen (TanStack Virtual). For a problem far below, it goes there.
- **The filters are in the address** of the list. So going back, sending a link and a bookmark work.
- New shared components are in the admin, not in `catalog`: long table, long text, several choices, picture, files, and the question before leaving.
- The web server of the admin also passes on `/files`, for the images.

**Constitution**: the pages are in `catalog` and use only what W2 gives to every module.
