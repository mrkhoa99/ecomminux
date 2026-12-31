/** How buyers can pay in a market, on its page. */
import { Loading, Message, Trouble, useMe } from "@ecomminux/admin";
import { Link } from "@tanstack/react-router";
import type { Market } from "../catalog/index.ts";
import { useMethods, useProviders } from "./data.ts";
import { texts } from "./texts.ts";

export default function PaymentOfMarket({ record }: { record: Market }) {
  const { data: me } = useMe();
  const methods = useMethods(record.id);
  const providers = useProviders();
  const error = methods.error ?? providers.error;
  const again = () => void Promise.all([methods.refetch(), providers.refetch()]);
  const all = methods.data?.methods ?? [];
  return (
    <section>
      <h2>{texts.ofMarket}</h2>
      {methods.data === undefined || !providers.data ? (
        error ? <Trouble error={error} again={again} /> : <Loading />
      ) : (
        <>
          {all.length === 0 ? <Message>{texts.noMethod}</Message> : null}
          {all.length > 0 ? (
            <ol>
              {all.map((one) => (
                <li key={one.provider}>{one.name}</li>
              ))}
            </ol>
          ) : null}
          {all
            .filter((one) => providers.data.some((other) => other.provider === one.provider && other.test))
            .map((one) => (
              <Message key={one.provider}>{texts.isTest(one.name)}</Message>
            ))}
        </>
      )}
      {me?.permissions.includes("payment.edit") ? (
        <p>
          <Link className="button" to="/payment/markets/$market" params={{ market: record.id }}>
            {texts.choose}
          </Link>
        </p>
      ) : null}
    </section>
  );
}
