import { choose } from "@ecomminux/admin/app";

export const texts = choose({
  en: {
    toContent: "Go to the content",
    menu: "Menu",
    signOut: "Sign out",
    start: "Start",
    hello: (name: string) => `Hello ${name}`,
    products: "Products",
    name: "Name",
    state: "State",
    search: "Search",
    empty: "There are no such products.",
  },
});
