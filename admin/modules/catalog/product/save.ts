import { ask, Refused, shop, useChange, type paths } from "@ecomminux/admin";
import { onPage, type Request } from "./draft.ts";

type Edit = paths["/v1/admin/catalog/products/{id}"]["patch"]["requestBody"]["content"]["application/json"];
type New = paths["/v1/admin/catalog/products"]["post"]["requestBody"]["content"]["application/json"];

/** The problems of the API, at the fields of the page. */
async function atFields<T>(request: Request<unknown>, sent: Promise<T>): Promise<T> {
  try {
    return await sent;
  } catch (error) {
    if (!(error instanceof Refused) || !error.problem.problems) throw error;
    const problems = error.problem.problems.map((one) => ({ ...one, field: onPage(one.field, request) }));
    throw new Refused({ ...error.problem, problems }, error.wait);
  }
}

export function useCreate() {
  const create = useChange((body: New, headers) => ask(shop.POST("/v1/admin/catalog/products", { body, headers })));
  return (request: Request<New>) => atFields(request, create.mutateAsync(request.body));
}

export function useEdit(id: string) {
  const edit = useChange((body: Edit, headers) =>
    ask(shop.PATCH("/v1/admin/catalog/products/{id}", { params: { path: { id } }, body, headers })),
  );
  return (request: Request<Omit<Edit, "version">>, version: string) =>
    atFields(request, edit.mutateAsync({ ...request.body, version }));
}
