/** What a module says about its part of the admin, in `admin/modules/<name>/index.ts`. Only types, so that the build can read it too. */
import type { paths } from "@ecomminux/client";
import type { ComponentType } from "react";

/** One text, or one for each language. Without the language of somebody, the English one is shown. */
export type Words = string | ({ en: string } & Readonly<Record<string, string>>);

type Loaded<Props> = () => Promise<{ default: ComponentType<Props> }>;

export interface Page {
  /** Begins with the name of the module, such as `/gift_cards/$id`. */
  address: string;
  title: Words;
  /** Such as `access.manage`. Without one, everybody who is signed in can see it. */
  permission?: string;
  /** Small numbers come first. 100 without it. `false`: not in the menu. */
  menu?: number | false;
  /** Is loaded when somebody opens the page. */
  content: Loaded<object>;
}

interface Kind<Name extends string, Props> {
  kind: Name;
  props: Props;
}
/** Something below or beside the content of a page. */
export type Panels<Shown> = Kind<"panels", { record: Shown }>;
/** One more column of a list. Each line gives its record. */
export type Columns<Line> = Kind<"columns", { record: Line }>;
/** Buttons for a record. */
export type Actions<Shown> = Kind<"actions", { record: Shown }>;
/** More fields in the form of a page. They are saved with it, by the module that added them. */
export type Fields<Shown> = Kind<"fields", { record: Shown }>;
/** Changes what a list asks for. */
export type Filters<Filter> = Kind<"filters", { filter: Filter; change: (part: Partial<Filter>) => void }>;

export interface ExampleProduct {
  name: string;
  price: { amount: string; currency: string };
  changed: string;
}

/** The person who is signed in. */
export type Me = paths["/v1/admin/access/me"]["get"]["responses"][200]["content"]["application/json"];

/** All places, with the type of what they give. A module adds its own with `declare module "@ecomminux/admin"`. */
export interface Places {
  "admin.start.panels": Panels<Me>;
  "admin.components.panels": Panels<ExampleProduct>;
  "admin.components.columns": Columns<ExampleProduct>;
  "admin.components.filters": Filters<{ name?: string }>;
  "admin.components.fields": Fields<ExampleProduct>;
  "admin.components.actions": Actions<ExampleProduct>;
}
export type PlaceName = keyof Places;

export type Part = {
  [Name in PlaceName]: {
    place: Name;
    /** Without the permission, the part is not shown and not loaded. */
    permission?: string;
    /** Small numbers come first. 100 without it. Then the names of the modules decide. */
    order?: number;
    content: Loaded<Places[Name]["props"]>;
  } & (Places[Name]["kind"] extends "columns" ? { title: Words } : { title?: never });
}[PlaceName];

export interface Module {
  pages?: readonly Page[];
  parts?: readonly Part[];
  /** The places on the pages of this module. */
  places?: {
    readonly [Name in PlaceName]?: {
      kind: Places[Name]["kind"];
      about: string;
      /** The new place, if this one goes away with the next major version. The page shows both until then. */
      ended?: PlaceName;
    };
  };
}
