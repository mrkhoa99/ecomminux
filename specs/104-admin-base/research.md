# Research: Basic admin

## What the tests found while it was built

- After a dialog was closed, the keyboard began at the top of the page again. The browser gives the focus back only if the dialog is closed before it is removed.
- After too many attempts, the shop answers with words for programs. The admin now says how long to wait, and the step with the phone can be tried again.
- A test for a missing permission passed without the check of the page, because the refusal of the API names the same permission. The test is stricter now.

## Checks

- The images were built and started with the shop: signing in works, the rules for the browser are on each answer, and the admin finds the shop again after its container was replaced. The image of the admin has 61 MB. GitHub does not build the images, but a test compares the rules in the image, the guide and the tests.
- 15 tests use the built admin in Chrome with a real shop, and 4 look at the files. Each test also fails if a page breaks the content security policy or writes an error to the console.
- Accessibility is checked by axe (WCAG 2.2 AA) on the pages, in light and dark colours. **No program finds every problem**, and nobody has used it with a real screen reader yet.
- The first page has 139 kB of compressed code (limit: 300 kB). The time of 2 seconds on an office computer was not measured on such a computer.
- 6 deliberate mistakes were all noticed: a page that does not look at its permission, a new retry key for the same change, an ended sign-in that loses the page, a picture from another company, a problem that is not connected to its field, and signing out only on this computer.
