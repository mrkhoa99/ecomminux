/** What every app for staff needs around its pages: the sign-in, and the permissions. */
import { Fragment, type ReactNode } from "react";
import { Button, Dialog, Title } from "./components/index.ts";
import { SignIn, SignInPage } from "./pages/sign-in.tsx";
import { signedOut, useSession } from "./session.ts";
import { ask, shop, useMe } from "./shop.ts";
import { texts } from "./texts/index.ts";

export async function signOut() {
  // Also without an answer, nobody is signed in on this computer any more.
  await ask(shop.DELETE("/v1/admin/access/sessions", { body: {} })).catch(() => undefined);
  signedOut();
}

/** Shows its content to people who are signed in. If the sign-in ends, the content stays, and the password is asked again. */
export function SignedInOnly({ children }: { children: ReactNode }) {
  const session = useSession();
  if (!session) return <SignInPage />;
  return (
    <>
      <Fragment key={session.staff}>{children}</Fragment>
      {session.ended ? (
        <Dialog title={texts.signIn.again}>
          <p>{texts.signIn.againWhy}</p>
          <SignIn />
          <Button onClick={signedOut}>{texts.signIn.signOut}</Button>
        </Dialog>
      ) : null}
    </>
  );
}

/** The API refuses it too. This only says so earlier. */
export function Allowed({ permission, children }: { permission?: string | undefined; children: ReactNode }) {
  const { data: me } = useMe();
  if (!me) return null;
  if (permission && !me.permissions.includes(permission)) {
    return (
      <>
        <Title>{texts.notAllowed}</Title>
        <p>{texts.permissionMissing(permission)}</p>
      </>
    );
  }
  return children;
}

export function Missing() {
  return <Title>{texts.pageMissing}</Title>;
}
