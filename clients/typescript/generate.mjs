// Makes the types of the client from the description of a shop: `node generate.mjs api.json`.
import { readFile, writeFile } from "node:fs/promises";
import openapiTS, { astToString } from "openapi-typescript";
import ts from "typescript";

const api = JSON.parse(await readFile(process.argv[2] ?? "api.json", "utf8"));

/** The requests that need a retry key. The others refuse it. */
const withKey = [];
/** The type of each body that is not JSON. */
const bodies = {};
for (const [address, path] of Object.entries(api.paths)) {
  for (const [method, request] of Object.entries(path)) {
    const name = `${method.toUpperCase()} ${address}`;
    const others = request.parameters.filter((one) => one.name !== "Idempotency-Key");
    if (others.length < request.parameters.length) withKey.push(name);
    // The client sends it by itself, so nobody has to give one.
    request.parameters = others;
    const type = Object.keys(request.requestBody?.content ?? {})[0];
    // For a message of a company, the sender decides.
    if (type && type !== "application/json" && type !== "*/*") bodies[name] = type;
  }
}
const file = ts.factory.createTypeReferenceNode("Blob");
const transform = (schema) => (schema.format === "binary" ? file : undefined);
const types = astToString(await openapiTS(api, { transform }));
const rules = `
export const withKey: ReadonlySet<string> = new Set(${JSON.stringify(withKey, null, 2)});
export const bodies: Readonly<Record<string, string>> = ${JSON.stringify(bodies, null, 2)};
`;
await writeFile(new URL("src/api.ts", import.meta.url), `// Made by generate.mjs. Do not change it.\n${types}${rules}`);
