/** Is written by `modules.ts` when the admin is built. */
declare module "virtual:modules" {
  export const modules: readonly { name: string; module: import("./places.ts").Module }[];
}
