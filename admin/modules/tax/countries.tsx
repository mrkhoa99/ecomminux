/** The tax rates of all countries. */
import { type Column, ShopForm, showCountry, showTime, Table, Title, useMe, useShopForm } from "@ecomminux/admin";
import { Link, useNavigate } from "@tanstack/react-router";
import { useMemo } from "react";
import { useCountries } from "./data.ts";
import { byTime, type Country } from "./rates.ts";
import { texts } from "./texts.ts";

export default function CountriesPage() {
  const { data, error, refetch } = useCountries();
  const { data: me } = useMe();
  const mayEdit = !!me?.permissions.includes("tax.edit");
  const columns = useMemo((): Column<Country>[] => {
    const now = Date.now();
    const rate = (one: Country["rates"][number]) => texts.rate(one.class, one.percent);
    return [
      {
        id: "country",
        title: texts.country,
        cell: (one) =>
          mayEdit ? (
            <Link to="/tax/countries/$country" params={{ country: one.country }}>
              {showCountry(one.country)}
            </Link>
          ) : (
            showCountry(one.country)
          ),
      },
      { id: "now", title: texts.now, cell: (one) => byTime(one.rates, now).now.map(rate).join(", ") },
      { id: "later", title: texts.later, cell: (one) => byTime(one.rates, now).later.map((other) => texts.from(rate(other), showTime(other.starts_at ?? ""))).join(", ") },
    ];
  }, [mayEdit]);
  return (
    <>
      <Title>{texts.title}</Title>
      <p>{texts.about}</p>
      {mayEdit ? <Choose /> : null}
      <Table name={texts.title} columns={columns} lines={data} empty={texts.none} error={error} again={() => void refetch()} />
    </>
  );
}

/** The page of a country is also there before it has rates. */
function Choose() {
  const navigate = useNavigate();
  const own = useShopForm({ country: "" }, async ({ country }) => {
    const code = country.trim().toUpperCase();
    if (code) await navigate({ to: "/tax/countries/$country", params: { country: code } });
  });
  return (
    <ShopForm of={own}>
      <div className="filters">
        <own.form.AppField name="country">{(field) => <field.TextField label={texts.country} hint={texts.countryHint} autoComplete="off" spellCheck={false} />}</own.form.AppField>
        <own.form.Send kind="other">{texts.set}</own.form.Send>
      </div>
    </ShopForm>
  );
}
