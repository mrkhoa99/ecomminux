import { QueryClientProvider } from "@tanstack/react-query";
import { createRootRoute, createRoute, createRouter, RouterProvider } from "@tanstack/react-router";
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { Frame } from "./frame.tsx";
import { Allowed, Missing } from "./gate.tsx";
import { pages } from "./pages/index.ts";
import { ForgottenPage, PasswordPage } from "./pages/password.tsx";
import { queries } from "./shop.ts";
import "./style.css";
import { language } from "./texts/index.ts";

const root = createRootRoute({ notFoundComponent: Missing });
const frame = createRoute({ getParentRoute: () => root, id: "frame", component: Frame, notFoundComponent: Missing });
const inside = pages.map((page) =>
  createRoute({
    getParentRoute: () => frame,
    path: page.address,
    component: () => (
      <Allowed permission={page.permission}>
        <page.Content />
      </Allowed>
    ),
  }),
);
const outside = [
  createRoute({ getParentRoute: () => root, path: "/password", component: PasswordPage }),
  createRoute({ getParentRoute: () => root, path: "/forgotten", component: ForgottenPage }),
];
const router = createRouter({ routeTree: root.addChildren([frame.addChildren(inside), ...outside]), scrollRestoration: true });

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
