/** How the shop sells in a market. */
import { ask, askAll, Button, type Column, Dialog, type paths, shop, ShopForm, Table, useChange, useShopForm } from "@ecomminux/admin";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useMemo, useState } from "react";
import { zones } from "./names.ts";
import { texts } from "./texts.ts";

type Channel = paths["/v1/admin/catalog/channels"]["get"]["responses"][200]["content"]["application/json"]["items"][number];

export function Channels({ market, mayEdit }: { market: string; mayEdit: boolean }) {
  const { data, error, refetch } = useQuery({
    queryKey: ["catalog.channels", market],
    queryFn: () => askAll((after) => shop.GET("/v1/admin/catalog/channels", { params: { query: after ? { market, after } : { market } } })),
  });
  /** `new` is for one that does not exist yet. */
  const [chosen, setChosen] = useState<Channel | "new">();
  const columns = useMemo(
    (): Column<Channel>[] => [
      { id: "name", title: texts.name, cell: (one) => one.name },
      { id: "code", title: texts.code, cell: (one) => one.code },
      { id: "zone", title: texts.zone, cell: (one) => one.time_zone ?? texts.ofMarket },
      { id: "state", title: texts.state, cell: (one) => (one.open ? texts.open : texts.closed) },
      ...(mayEdit
        ? [
            {
              id: "change",
              title: texts.change,
              cell: (one: Channel) => (
                <Button aria-label={texts.changeOf(one.name)} onClick={() => setChosen(one)}>
                  {texts.change}
                </Button>
              ),
            },
          ]
        : []),
    ],
    [mayEdit],
  );
  return (
    <section>
      <h2>{texts.channels}</h2>
      <Table name={texts.channels} columns={columns} lines={data} empty={texts.noChannel} error={error} again={() => void refetch()} />
      {mayEdit ? (
        <p>
          <Button onClick={() => setChosen("new")}>{texts.addChannel}</Button>
        </p>
      ) : null}
      {chosen ? <Edit market={market} channel={chosen === "new" ? undefined : chosen} close={() => setChosen(undefined)} /> : null}
    </section>
  );
}

function Edit({ market, channel, close }: { market: string; channel: Channel | undefined; close: () => void }) {
  const queries = useQueryClient();
  // An empty time zone means the one of the market.
  const start = { code: "", name: channel?.name ?? "", time_zone: channel?.time_zone ?? "", open: channel?.open ?? false };
  const [choices] = useState(() => [{ value: "", label: texts.ofMarket }, ...zones(start.time_zone)]);
  const change = useChange(({ code, ...others }: typeof start, headers) =>
    channel
      ? ask(shop.PATCH("/v1/admin/catalog/channels/{channel}", { params: { path: { channel: channel.code } }, headers, body: { version: channel.version, ...others } }))
      : ask(shop.POST("/v1/admin/catalog/channels", { headers, body: { market, code: code.trim(), ...others } })),
  );
  const own = useShopForm(
    start,
    async (values) => {
      try {
        await change.mutateAsync(values);
      } finally {
        // Also after a refusal, because somebody else may have changed it.
        await queries.invalidateQueries();
      }
    },
    close,
  );
  const { AppField, Send } = own.form;
  return (
    <Dialog title={channel ? texts.changeOf(channel.name) : texts.addChannel} close={close}>
      <ShopForm of={own}>
        <AppField name="name">{(field) => <field.TextField label={texts.name} autoComplete="off" />}</AppField>
        {channel ? null : (
          <AppField name="code">{(field) => <field.TextField label={texts.code} hint={texts.channelCodeHint} autoComplete="off" spellCheck={false} />}</AppField>
        )}
        <AppField name="time_zone">{(field) => <field.ChoiceField label={texts.zone} choices={choices} />}</AppField>
        <AppField name="open">{(field) => <field.CheckField label={texts.openChannel} hint={texts.openChannelHint} />}</AppField>
        <div className="row">
          <Button onClick={close}>{texts.cancel}</Button>
          <Send>{channel ? texts.save : texts.addChannel}</Send>
        </div>
      </ShopForm>
    </Dialog>
  );
}
