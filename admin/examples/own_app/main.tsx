/** An example of an app of one's own, with our sign-in and one list. See docs/guides/new-admin-ui.md. */
import { Allowed, ForgottenPage, language, Missing, PasswordPage, queries } from "@ecomminux/admin/app";
import "@ecomminux/admin/style.css";
import { QueryClientProvider } from "@tanstack/react-query";
import { createRootRoute, createRoute, createRouter, RouterProvider } from "@tanstack/react-router";
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { Frame } from "./frame.tsx";
import { ProductsPage } from "./products.tsx";
import { StartPage } from "./start.tsx";

const root = createRootRoute({ notFoundComponent: Missing });
const frame = createRoute({ getParentRoute: () => root, id: "frame", component: Frame, notFoundComponent: Missing });
const inside = [
  createRoute({ getParentRoute: () => frame, path: "/", component: StartPage }),
  createRoute({
    getParentRoute: () => frame,
    path: "/products",
    component: () => (
      <Allowed permission="catalog.view">
        <ProductsPage />
      </Allowed>
    ),
  }),
];
// For people who are not signed in. The links in the emails of the shop, and the sign-in, lead to these addresses.
const outside = [
  createRoute({ getParentRoute: () => root, path: "/password", component: PasswordPage }),
  createRoute({ getParentRoute: () => root, path: "/forgotten", component: ForgottenPage }),
];
const router = createRouter({ routeTree: root.addChildren([frame.addChildren(inside), ...outside]) });

document.documentElement.lang = language;
const place = document.getElementById("root");
if (place) {
  createRoot(place).render(
    <StrictMode>
      <QueryClientProvider client={queries}>
        <RouterProvider router={router} />
      </QueryClientProvider>
    </StrictMode>,
  );
}
