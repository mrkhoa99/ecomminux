/** What is around each page: the menu, the person, and the sign-in if there is none. */
import { Link, Outlet, useLocation } from "@tanstack/react-router";
import { Component, type PropsWithChildren, type ReactNode, Suspense, useEffect, useState } from "react";
import { Button, Dialog, Loading, Message, Title, Trouble } from "./components/index.ts";
import { type Page, pages } from "./pages/index.ts";
import { SignIn, SignInPage } from "./pages/sign-in.tsx";
import { signedOut, useSession } from "./session.ts";
import { ask, shop, useMe } from "./shop.ts";
import { texts } from "./texts/index.ts";

/** A mistake in one page must not take the menu away. */
class Safe extends Component<PropsWithChildren, { isBroken: boolean }> {
  override state = { isBroken: false };
  static getDerivedStateFromError() {
    return { isBroken: true };
  }
  override render(): ReactNode {
    return this.state.isBroken ? <Message kind="bad">{texts.pageBroken}</Message> : this.props.children;
  }
}

async function signOut() {
  // Also without an answer, nobody is signed in on this computer any more.
  await ask(shop.DELETE("/v1/admin/access/sessions", { body: {} })).catch(() => undefined);
  signedOut();
}

export function Frame() {
  const session = useSession();
  const { pathname } = useLocation();
  const staff = session?.staff;
  if (!session) return <SignInPage />;
  return (
    <>
      <SignedIn key={staff} pathname={pathname} />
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

function SignedIn({ pathname }: { pathname: string }) {
  const { data: me, error, refetch } = useMe();
  const [isOpen, setOpen] = useState(false);
  useEffect(() => setOpen(false), [pathname]);
  if (!me) return <main className="alone">{error ? <Trouble error={error} again={() => void refetch()} /> : <Loading />}</main>;
  const may = (page: Page) => !page.permission || me.permissions.includes(page.permission);
  return (
    <div className="frame">
      <a className="skip" href="#content">
        {texts.toContent}
      </a>
      <header>
        <Button aria-expanded={isOpen} aria-controls="menu" onClick={() => setOpen(!isOpen)}>
          {texts.menu}
        </Button>
        <nav id="menu" aria-label={texts.menu} data-open={isOpen}>
          <ul>
            {pages
              .filter((page) => may(page) && !page.isHidden)
              .map((page) => (
                <li key={page.address}>
                  <Link to={page.address} activeOptions={{ exact: page.address === "/" }}>
                    {page.title}
                  </Link>
                </li>
              ))}
          </ul>
        </nav>
        <span className="person">{me.name}</span>
        <Button onClick={() => void signOut()}>{texts.signIn.signOut}</Button>
      </header>
      <main id="content" tabIndex={-1}>
        <Safe key={pathname}>
          <Suspense fallback={<Loading />}>
            <Outlet />
          </Suspense>
        </Safe>
      </main>
    </div>
  );
}

/** The API refuses it too. This only says so earlier. */
export function Allowed({ page }: { page: Page }) {
  const { data: me } = useMe();
  if (!me) return null;
  if (page.permission && !me.permissions.includes(page.permission)) {
    return (
      <>
        <Title>{texts.notAllowed}</Title>
        <p>{texts.permissionMissing(page.permission)}</p>
      </>
    );
  }
  return <page.content />;
}

export function Missing() {
  return <Title>{texts.pageMissing}</Title>;
}
