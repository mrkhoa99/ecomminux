import { AskBeforeLeaving, Loading, ShopForm, Title, Trouble, useShopForm } from "@ecomminux/admin";
import { useStore } from "@tanstack/react-form";
import { useQueryClient } from "@tanstack/react-query";
import { useNavigate } from "@tanstack/react-router";
import { useMemo, useRef } from "react";
import { texts } from "../texts.ts";
import { emptyDraft, toCreate } from "./draft.ts";
import { ProductFields } from "./fields.tsx";
import { type Known, useKnown } from "./known.ts";
import { useCreate } from "./save.ts";

export default function NewProductPage() {
  const { data: known, error, refetch } = useKnown();
  return (
    <>
      <Title>{texts.newTitle}</Title>
      {known ? <NewProduct known={known} /> : error ? <Trouble error={error} again={() => void refetch()} /> : <Loading />}
    </>
  );
}

function NewProduct({ known }: { known: Known }) {
  const start = useMemo(() => emptyDraft(known.attributes), [known]);
  const create = useCreate();
  const navigate = useNavigate();
  const queries = useQueryClient();
  const made = useRef("");
  const own = useShopForm(
    start,
    async (draft) => {
      made.current = (await create(toCreate(draft, known.attributes))).id;
    },
    () => {
      void queries.invalidateQueries({ queryKey: ["catalog.products"] });
      void navigate({ to: "/catalog/products/$id", params: { id: made.current }, replace: true, ignoreBlocker: true });
    },
  );
  const isChanged = useStore(own.form.store, (state) => state.values !== start && JSON.stringify(state.values) !== JSON.stringify(start));
  return (
    <>
      <AskBeforeLeaving when={isChanged} />
      <ShopForm of={own}>
        <ProductFields form={own.form} start={start} known={known} isNew />
        <div className="row">
          <own.form.Send>{texts.create}</own.form.Send>
        </div>
      </ShopForm>
    </>
  );
}
