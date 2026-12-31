/**
 * The package `@ecomminux/admin/app`: what an app of one's own can use. It needs React, TanStack Query and TanStack Router.
 * Something here changes only with a new major version. Places are not here, because they belong to the modules of the admin.
 */
export type { components, paths } from "@ecomminux/client";
export {
  AskBeforeLeaving,
  Button,
  type Column,
  Dialog,
  Facts,
  FileButton,
  Loading,
  LongTable,
  Message,
  Picture,
  Safe,
  ShopForm,
  Table,
  Title,
  Trouble,
  useProblems,
  useShopForm,
} from "./components/index.ts";
export { Allowed, Missing, SignedInOnly, signOut } from "./gate.tsx";
export { ForgottenPage, PasswordPage } from "./pages/password.tsx";
export { ask, askAll, queries, Refused, shop, useChange, useMe } from "./shop.ts";
export { showMoney, showTime } from "./show.ts";
export { choose, language } from "./texts/index.ts";
