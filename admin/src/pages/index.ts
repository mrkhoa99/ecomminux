/** All pages for people who are signed in, in the order of the menu. */
import { type ComponentType, lazy } from "react";
import { texts } from "../texts/index.ts";

export interface Page {
  address: string;
  title: string;
  /** Such as `access.manage`. Without one, everybody who is signed in can see it. */
  permission?: string;
  /** Not for everybody's menu. */
  isHidden?: boolean;
  /** Is loaded when somebody opens the page. */
  content: ComponentType;
}

export const pages: readonly Page[] = [
  { address: "/", title: texts.start.title, content: lazy(() => import("./start.tsx")) },
  {
    address: "/staff",
    title: texts.staff.title,
    permission: "access.manage",
    content: lazy(() => import("./staff.tsx")),
  },
  { address: "/components", title: texts.components.title, isHidden: true, content: lazy(() => import("./components.tsx")) },
];
