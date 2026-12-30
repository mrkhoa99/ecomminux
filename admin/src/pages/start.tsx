import { Title } from "../components/index.ts";
import { Place } from "../parts.tsx";
import { useMe } from "../shop.ts";
import { texts } from "../texts/index.ts";

export default function StartPage() {
  const { data: me } = useMe();
  if (!me) return null;
  return (
    <>
      <Title>{texts.start.title}</Title>
      <p>{texts.start.hello(me.name)}</p>
      <h2>{texts.start.roles}</h2>
      {me.owner ? <p>{texts.start.owner}</p> : null}
      {me.roles.length === 0 ? <p>{texts.start.noRoles}</p> : null}
      <ul>
        {me.roles.map((role) => (
          <li key={role.id}>{role.name}</li>
        ))}
      </ul>
      <Place name="admin.start.panels" record={me} />
    </>
  );
}
