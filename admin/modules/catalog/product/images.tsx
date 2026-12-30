/** The images of a product. Each change is saved at once, as one complete list. */
import { ask, Button, Dialog, FileButton, Picture, shop, ShopForm, Trouble, useChange, useShopForm } from "@ecomminux/admin";
import { useState } from "react";
import type { Product } from "../index.ts";
import { texts } from "../texts.ts";

const own = texts.images;
type Image = Product["images"]["items"][number];
type Wanted = { id: string; text?: string } | { file: string };

interface Props {
  product: Product;
  isLocked: boolean;
  changed: () => Promise<void>;
}

export function ImagesPart({ product, isLocked, changed }: Props) {
  const images = product.images.items;
  const [asked, setAsked] = useState<string>();
  const save = useChange(async (wanted: Wanted[], headers) => {
    const params = { path: { id: product.id } };
    const body = { images: wanted, version: product.images.version };
    await ask(shop.PUT("/v1/admin/catalog/products/{id}/images", { params, headers, body }));
    await changed();
  });
  const upload = useChange(async (files: File[]) => {
    const added: Wanted[] = [];
    // One after the other, so that their order stays, and the shop is not flooded.
    for (const file of files) {
      const header = { "File-Name": encodeURIComponent(file.name) };
      const { id } = await ask(shop.POST("/v1/admin/catalog/files/product_image", { params: { header }, body: file }));
      added.push({ file: id });
    }
    await save.mutateAsync([...images.map(({ id }) => ({ id })), ...added]);
  });
  const isBusy = save.isPending || upload.isPending;
  const put = (list: Image[]) => save.mutate(list.map(({ id }) => ({ id })));
  const move = (from: number, to: number) => {
    const rest = images.filter((_, place) => place !== from);
    const moved = images[from];
    if (moved && !isBusy) put([...rest.slice(0, to), moved, ...rest.slice(to)]);
  };
  const error = upload.error ?? save.error;
  return (
    <section aria-label={own.title}>
      <h2>{own.title}</h2>
      {isLocked ? null : <p className="hint">{own.why}</p>}
      {error ? <Trouble error={error} /> : null}
      {images.length === 0 ? <p className="empty">{own.none}</p> : null}
      <ul className="pictures">
        {images.map((image, place) => (
          <li key={image.id}>
            <Picture image={image} size="large" />
            {isLocked ? (
              <p>{image.text}</p>
            ) : (
              <>
                <ImageText
                  key={image.text}
                  image={image}
                  save={(text) => save.mutateAsync(images.map(({ id }) => (id === image.id ? { id, text } : { id })))}
                />
                <div className="row">
                  {place > 0 ? (
                    <>
                      <Button aria-label={own.first(place + 1)} onClick={() => move(place, 0)}>
                        ⇤
                      </Button>
                      <Button aria-label={own.earlier(place + 1)} onClick={() => move(place, place - 1)}>
                        ←
                      </Button>
                    </>
                  ) : null}
                  <Button aria-label={own.remove(place + 1)} onClick={() => setAsked(image.id)}>
                    ×
                  </Button>
                </div>
              </>
            )}
          </li>
        ))}
      </ul>
      {isLocked ? null : (
        <FileButton accept="image/*" busy={isBusy} choose={(files) => files.length > 0 && upload.mutate(files)}>
          {own.add}
        </FileButton>
      )}
      {asked ? (
        <Dialog title={own.question} close={() => setAsked(undefined)}>
          <div className="row">
            <Button onClick={() => setAsked(undefined)}>{own.cancel}</Button>
            <Button
              kind="danger"
              onClick={() => {
                setAsked(undefined);
                put(images.filter(({ id }) => id !== asked));
              }}
            >
              {own.removeIt}
            </Button>
          </div>
        </Dialog>
      ) : null}
    </section>
  );
}

function ImageText({ image, save }: { image: Image; save: (text: string) => Promise<unknown> }) {
  const form = useShopForm({ text: image.text ?? "" }, ({ text }) => save(text));
  return (
    <ShopForm of={form}>
      <form.form.AppField name="text">{(field) => <field.TextField label={own.text} hint={own.textHint} />}</form.form.AppField>
      <form.form.Send kind="other">{own.saveText}</form.form.Send>
    </ShopForm>
  );
}
