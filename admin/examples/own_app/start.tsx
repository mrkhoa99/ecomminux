import { Title, useMe } from "@ecomminux/admin/app";
import { texts } from "./texts.ts";

export function StartPage() {
  const { data: me } = useMe();
  return (
    <>
      <Title>{texts.start}</Title>
      <p>{texts.hello(me?.name ?? "")}</p>
    </>
  );
}
