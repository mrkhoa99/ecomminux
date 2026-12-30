/** What is around each page: the menu and the person. */
import { Link, Outlet, useLocation } from "@tanstack/react-router";
import { Suspense, useEffect, useState } from "react";
import { Button, Loading, Message, Safe, Trouble } from "./components/index.ts";
import { SignedInOnly, signOut } from "./gate.tsx";
import { type OwnPage, pages } from "./pages/index.ts";
import { useMe } from "./shop.ts";
import { texts } from "./texts/index.ts";

export function Frame() {
  const { pathname } = useLocation();
  return (
    <SignedInOnly>
      <SignedIn pathname={pathname} />
    </SignedInOnly>
  );
}

function SignedIn({ pathname }: { pathname: string }) {
  const { data: me, error, refetch } = useMe();
  const [isOpen, setOpen] = useState(false);
  useEffect(() => setOpen(false), [pathname]);
  if (!me) return <main className="alone">{error ? <Trouble error={error} again={() => void refetch()} /> : <Loading />}</main>;
  const may = (page: OwnPage) => !page.permission || me.permissions.includes(page.permission);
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
              .filter((page) => may(page) && page.menu !== false)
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
        <Safe key={pathname} broken={<Message kind="bad">{texts.pageBroken}</Message>}>
          <Suspense fallback={<Loading />}>
            <Outlet />
          </Suspense>
        </Safe>
      </main>
    </div>
  );
}
