/** The password, then every step that the shop asks for. */
import { Link } from "@tanstack/react-router";
import { useEffect, useState } from "react";
import { encode } from "uqr";
import { Loading, Message, ShopForm, Title, Trouble, useShopForm, Button } from "../components/index.ts";
import { device, keepDevice, signedIn } from "../session.ts";
import { ask, Refused, shop } from "../shop.ts";
import { texts } from "../texts/index.ts";

/** The answer after a password or a step: a session, or the next step. */
type Answer = Awaited<ReturnType<typeof sendPassword>>;
interface Step {
  step: string;
  continue: string;
}

const sendPassword = (email: string, password: string) =>
  ask(shop.POST("/v1/admin/access/sessions", { body: { email, password, device: device() } }));

/** Gives the next step, if there is one. */
export function take(answer: Answer): Step | undefined {
  keepDevice(answer.device);
  if ("step" in answer) return { step: answer.step, continue: answer.continue };
  signedIn(answer.session, answer.staff);
  return undefined;
}

export function SignInPage() {
  return (
    <main className="alone">
      <Title>{texts.signIn.title}</Title>
      <SignIn />
      <p>
        <Link to="/forgotten">{texts.signIn.forgotten}</Link>
      </p>
    </main>
  );
}

export function SignIn() {
  const [step, setStep] = useState<Step>();
  const own = useShopForm({ email: "", password: "" }, async ({ email, password }) => {
    setStep(take(await sendPassword(email, password)));
  });
  if (step) return <Steps first={step} startAgain={() => setStep(undefined)} />;
  return (
    <ShopForm of={own}>
      <own.form.AppField name="email">
        {(field) => <field.TextField label={texts.signIn.email} type="email" autoComplete="username" />}
      </own.form.AppField>
      <own.form.AppField name="password">
        {(field) => <field.TextField label={texts.signIn.password} type="password" autoComplete="current-password" />}
      </own.form.AppField>
      <own.form.Send>{texts.signIn.send}</own.form.Send>
    </ShopForm>
  );
}

/** Another module can add a step, so there can be several. */
export function Steps({ first, startAgain }: { first: Step; startAgain?: () => void }) {
  const [step, setStep] = useState(first);
  return (
    <>
      {step.step === "phone_code" ? <Phone key={step.continue} step={step} next={setStep} /> : null}
      {step.step !== "phone_code" ? (
        <Code key={step.continue} step={step} next={setStep} label={texts.signIn.otherStep(step.step)} />
      ) : null}
      {startAgain ? <Button onClick={startAgain}>{texts.signIn.startAgain}</Button> : null}
    </>
  );
}

interface StepProps {
  step: Step;
  next: (step: Step) => void;
}

function Code({ step, next, label, hint }: StepProps & { label: string; hint?: string }) {
  const own = useShopForm({ answer: "" }, async ({ answer }) => {
    const body = { ...step, answer: answer.trim() };
    const following = take(await ask(shop.POST("/v1/admin/access/sessions/steps", { body })));
    if (following) next(following);
  });
  return (
    <ShopForm of={own}>
      <own.form.AppField name="answer">
        {(field) => (
          <field.TextField label={label} {...(hint ? { hint } : {})} autoComplete="one-time-code" spellCheck={false} />
        )}
      </own.form.AppField>
      <own.form.Send>{texts.signIn.sendCode}</own.form.Send>
    </ShopForm>
  );
}

interface Setup {
  secret: string;
  url: string;
  spare_codes: string[];
}

const setups = new Map<string, Promise<Setup | null>>();

/** `null` if there is a phone already. Asked once for each sign-in, because a second setup would replace the first. */
function setUp(key: string): Promise<Setup | null> {
  const known = setups.get(key);
  if (known) return known;
  const asked = ask(shop.POST("/v1/admin/second_step/setups", { body: { continue: key } })).catch((error: unknown) => {
    if (error instanceof Refused && error.problem.status === 409) return null;
    setups.delete(key);
    throw error;
  });
  setups.set(key, asked);
  return asked;
}

function Phone({ step, next }: StepProps) {
  const [setup, setSetup] = useState<Setup | null>();
  const [error, setError] = useState<unknown>();
  const [attempt, setAttempt] = useState(0);
  useEffect(() => {
    let isHere = true;
    setUp(step.continue).then(
      (one) => isHere && setSetup(one),
      (error: unknown) => isHere && setError(error),
    );
    return () => {
      isHere = false;
    };
  }, [step.continue, attempt]);
  const again = () => {
    setError(undefined);
    setAttempt(attempt + 1);
  };
  if (error) return <Trouble error={error} again={again} />;
  if (setup === undefined) return <Loading />;
  const code = <Code step={step} next={next} label={texts.signIn.code} hint={texts.signIn.codeHint} />;
  if (!setup) return code;
  return (
    <section>
      <h2>{texts.phone.title}</h2>
      <p>{texts.phone.why}</p>
      <h3>{texts.phone.scan}</h3>
      <Picture text={setup.url} />
      <p>{texts.phone.secret}</p>
      <p>
        <code className="secret">{setup.secret}</code>
      </p>
      <h3>{texts.phone.keep}</h3>
      <Message>{texts.phone.keepWhy}</Message>
      <ul className="codes">
        {setup.spare_codes.map((one) => (
          <li key={one}>
            <code>{one}</code>
          </li>
        ))}
      </ul>
      <h3>{texts.phone.enter}</h3>
      {code}
    </section>
  );
}

/** A QR code, made here, because the secret must not go to another company. */
function Picture({ text }: { text: string }) {
  const { data, size } = encode(text, { border: 4 });
  const dots = data.flatMap((line, y) => line.flatMap((isDark, x) => (isDark ? [`M${x} ${y}h1v1h-1z`] : [])));
  return (
    <svg className="picture" viewBox={`0 0 ${size} ${size}`} role="img" aria-label={texts.phone.picture}>
      <rect width={size} height={size} fill="#fff" />
      <path d={dots.join("")} fill="#000" />
    </svg>
  );
}
