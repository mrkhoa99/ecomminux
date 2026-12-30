/** Both pages for a new password. The link in the email has the code behind `#`, so no server on the way sees it. */
import { Link, useNavigate } from "@tanstack/react-router";
import { useState } from "react";
import { Message, ShopForm, Title, useShopForm } from "../components/index.ts";
import { signedOut } from "../session.ts";
import { ask, shop, useChange } from "../shop.ts";
import { texts } from "../texts/index.ts";
import { Steps, take } from "./sign-in.tsx";

export function PasswordPage() {
  const [code] = useState(() => location.hash.slice(1));
  const [step, setStep] = useState<{ step: string; continue: string }>();
  const go = useNavigate();
  const own = useShopForm({ password: "" }, async ({ password }) => {
    const next = take(await ask(shop.PUT("/v1/admin/access/password", { body: { code, password } })));
    // The code has worked, and nobody should find it in the history.
    history.replaceState(history.state, "", location.pathname);
    if (next) {
      signedOut();
      setStep(next);
    } else await go({ to: "/" });
  });
  return (
    <main className="alone">
      <Title>{texts.password.title}</Title>
      {step ? <Steps first={step} /> : null}
      {!code ? (
        <Message kind="bad">
          <p>{texts.password.noCode}</p>
          <p>{texts.password.noCodeWhy}</p>
        </Message>
      ) : null}
      {code && !step ? (
        <ShopForm of={own}>
          <own.form.AppField name="password">
            {(field) => (
              <field.TextField
                label={texts.password.new}
                hint={texts.password.hint}
                type="password"
                autoComplete="new-password"
              />
            )}
          </own.form.AppField>
          <own.form.Send>{texts.password.send}</own.form.Send>
        </ShopForm>
      ) : null}
      <p>
        <Link to="/forgotten">{texts.signIn.forgotten}</Link>
      </p>
    </main>
  );
}

export function ForgottenPage() {
  const [isSent, setSent] = useState(false);
  const reset = useChange(async (body: { email: string }, headers) => {
    // The shop limits how often one visitor asks.
    const { visitor } = await ask(shop.POST("/v1/kernel/visitors"));
    return ask(shop.POST("/v1/admin/access/password-resets", { body, headers: { ...headers, Visitor: visitor } }));
  });
  const own = useShopForm({ email: "" }, async (values) => {
    await reset.mutateAsync(values);
    setSent(true);
  });
  return (
    <main className="alone">
      <Title>{isSent ? texts.forgotten.sent : texts.forgotten.title}</Title>
      {isSent ? <Message kind="good">{texts.forgotten.sentWhy}</Message> : <p>{texts.forgotten.why}</p>}
      {isSent ? null : (
        <ShopForm of={own}>
          <own.form.AppField name="email">
            {(field) => <field.TextField label={texts.signIn.email} type="email" autoComplete="username" />}
          </own.form.AppField>
          <own.form.Send>{texts.forgotten.send}</own.form.Send>
        </ShopForm>
      )}
      <p>
        <Link to="/">{texts.forgotten.back}</Link>
      </p>
    </main>
  );
}
