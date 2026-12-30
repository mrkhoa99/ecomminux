import { AskBeforeLeaving, Button, Loading, Message, Place, Refused, ShopForm, Title, Trouble, useMe, useShopForm } from "@ecomminux/admin";
import { useStore } from "@tanstack/react-form";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useParams } from "@tanstack/react-router";
import { useMemo, useState } from "react";
import type { Product } from "../index.ts";
import { texts } from "../texts.ts";
import { draftOf, toPatch } from "./draft.ts";
import { ProductFields } from "./fields.tsx";
import { ImagesPart } from "./images.tsx";
import { type Known, productQuery, useKnown } from "./known.ts";
import { useEdit } from "./save.ts";
import { SellingPart } from "./selling.tsx";

export default function EditProductPage() {
  const { id = "" }: { id?: string } = useParams({ strict: false });
  const product = useQuery(productQuery(id));
  const known = useKnown();
  if (product.data && known.data) return <EditProduct key={id} first={product.data} known={known.data} />;
  const error = product.error ?? known.error;
  const again = () => void Promise.all([product.refetch(), known.refetch()]);
  return (
    <>
      <Title>{texts.title}</Title>
      {error ? <Trouble error={error} again={again} /> : <Loading />}
    </>
  );
}

function EditProduct({ first, known }: { first: Product; known: Known }) {
  const { data: me } = useMe();
  const queries = useQueryClient();
  /** What is saved, as far as this page knows. */
  const [product, setProduct] = useState(first);
  const [isSaved, setSaved] = useState(false);
  const start = useMemo(() => draftOf(product, known.attributes), [product, known]);
  const edit = useEdit(product.id);

  const load = async () => {
    const fresh = await queries.fetchQuery({ ...productQuery(product.id), staleTime: 0 });
    void queries.invalidateQueries({ queryKey: ["catalog.products"] });
    return fresh;
  };
  /** Shows what is in the shop now. */
  const showSaved = async () => {
    const fresh = await load();
    setProduct(fresh);
    own.form.reset(draftOf(fresh, known.attributes));
  };
  const own = useShopForm(
    start,
    async (draft) => {
      setSaved(false);
      const request = toPatch(start, draft, known.attributes);
      if (Object.keys(request.body).length === 0) return;
      const { version } = await edit(request, product.version);
      // If the fields of another module are refused now, the product itself can be sent again.
      setProduct((one) => ({ ...one, version }));
      await showSaved();
    },
    () => setSaved(true),
  );
  const isChanged = useStore(own.form.store, (state) => state.values !== start && JSON.stringify(state.values) !== JSON.stringify(start));
  const isLocked = product.state === "archived" || !me?.permissions.includes("catalog.edit");
  const isConflict = own.error instanceof Refused && own.error.problem.code === "conflict";
  // These two are saved at once, and what is written in the form stays. Each takes only its own part of what is new. With the
  // newest version of the product, the next save would write over what somebody else has changed.
  const stateChanged = (state: Product["state"], version: string) => {
    void queries.invalidateQueries({ queryKey: ["catalog.products"] });
    setProduct((one) => ({ ...one, state, version }));
  };
  const imagesChanged = async () => {
    const { images } = await load();
    setProduct((one) => ({ ...one, images }));
  };
  return (
    <>
      <AskBeforeLeaving when={isChanged} />
      <Title>{product.name}</Title>
      <SellingPart product={product} known={known} isChanged={isChanged} changed={stateChanged} />
      {isConflict ? (
        <Message kind="bad">
          <p>{texts.changed}</p>
          <Button onClick={() => void showSaved().then(() => own.clear())}>{texts.load}</Button>
        </Message>
      ) : null}
      <ShopForm of={own} isLocked={isLocked}>
        <ProductFields form={own.form} start={start} known={known}>
          <Place name="catalog.product.fields" record={product} />
        </ProductFields>
        {isLocked ? null : (
          <div className="row">
            <own.form.Send>{texts.save}</own.form.Send>
          </div>
        )}
        {isSaved && !isChanged ? <Message kind="good">{texts.saved}</Message> : null}
        {isChanged ? <p className="hint">{texts.unsaved}</p> : null}
      </ShopForm>
      <ImagesPart product={product} isLocked={isLocked} changed={imagesChanged} />
      <Place name="catalog.product.panels" record={product} />
    </>
  );
}
