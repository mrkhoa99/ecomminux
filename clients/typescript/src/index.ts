import createFetch, { type Client } from "openapi-fetch";
import { bodies, type components, type paths, withKey } from "./api.js";

export type { components, operations, paths } from "./api.js";

/** The answer of every request that was refused. `code` is for programs, and `detail` for people. */
export type Problem = components["schemas"]["Problem"];

type Text = string | undefined | (() => string | undefined);

export interface Options {
  /** Such as `https://shop.example.com`. */
  address: string;
  /** The key of an app, or the session of a customer. A function is asked before each request. */
  key?: Text;
  /** From `POST /v1/kernel/visitors`, for somebody who is not signed in. */
  visitor?: Text;
  /** Instead of the `fetch` of the platform, for example for a cache. */
  fetch?: (request: Request) => Promise<Response>;
}

export type Shop = Client<paths>;

const read = (text: Text) => (typeof text === "function" ? text() : text);

/**
 * A client for one shop. It gives `data` or `error`, and throws only if there is no answer.
 *
 * Each change gets a new `Idempotency-Key`. To send the same change again after an error of the network, give the same key
 * both times: `headers: { "Idempotency-Key": key }`.
 */
export function connect(options: Options): Shop {
  const shop = createFetch<paths>({
    baseUrl: options.address,
    ...(options.fetch ? { fetch: options.fetch } : {}),
    // A file or lines go as they are.
    bodySerializer: (body: unknown) =>
      typeof body === "string" || body instanceof Blob || body instanceof ArrayBuffer ? body : JSON.stringify(body),
  });
  shop.use({
    onRequest({ request, schemaPath }) {
      const name = `${request.method} ${schemaPath}`;
      const { headers } = request;
      const key = read(options.key);
      const visitor = read(options.visitor);
      if (key && !headers.has("Authorization")) headers.set("Authorization", `Bearer ${key}`);
      if (visitor && !headers.has("Visitor")) headers.set("Visitor", visitor);
      if (withKey.has(name) && !headers.has("Idempotency-Key")) {
        headers.set("Idempotency-Key", crypto.randomUUID());
      }
      const type = bodies[name];
      if (type) headers.set("Content-Type", type);
      return request;
    },
  });
  return shop;
}
