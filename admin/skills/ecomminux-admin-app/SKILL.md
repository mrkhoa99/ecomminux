---
name: ecomminux-admin-app
description: Builds a separate app for the staff of an ecomminux shop, with sign-in, permissions, lists, retry keys and errors, instead of pages in the admin. Use when somebody wants an admin or staff app of their own, such as one for a warehouse.
---

# Build an app of one's own for staff

All paths begin at the folder of the project.

1. **Is an app needed?** Read "An app of your own" in `docs/guides/new-admin-ui.md`. If one or a few pages are enough, say so, and offer the skill `ecomminux-admin-plan`.
2. **Copy the example** `admin/examples/own_app` as "Start" in the guide says. Do not write the sign-in yourself, and do not copy files out of `admin/src`.
3. **Use only the packages** that the guide allows in "What you can use". With another library than React, read "Without React" there.
4. **Go through "Keep these"** in the guide, point by point. Each one protects people from losing their work or their account.
5. **Make the frame and the pages your own.** For requests, the skill `ecomminux-admin-request` counts here too, with `@ecomminux/admin/app` instead of `@ecomminux/admin`.
6. **Test the sign-in** with the same cases as `admin/tests/sign-in.spec.ts`: a wrong password, a second step, a session that ends while somebody writes, a missing permission, and the link from an email.
7. **Look at it** with the skill `ecomminux-admin-look` and `--app`.

Never put a key, a password or the address of a real shop into the code.
