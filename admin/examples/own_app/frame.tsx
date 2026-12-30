/** What is around each page. This is the part to make your own. */
import { Button, Loading, SignedInOnly, signOut, Trouble, useMe } from "@ecomminux/admin/app";
import { Link, Outlet } from "@tanstack/react-router";
import { texts } from "./texts.ts";

export function Frame() {
  return (
    <SignedInOnly>
      <SignedIn />
    </SignedInOnly>
  );
}

function SignedIn() {
  const { data: me, error, refetch } = useMe();
  if (!me) return <main className="alone">{error ? <Trouble error={error} again={() => void refetch()} /> : <Loading />}</main>;
  return (
    <div className="frame">
      <a className="skip" href="#content">
        {texts.toContent}
      </a>
      <header>
        <nav aria-label={texts.menu}>
          <ul>
            <li>
              <Link to="/">{texts.start}</Link>
            </li>
            {me.permissions.includes("catalog.view") ? (
              <li>
                <Link to="/products">{texts.products}</Link>
              </li>
            ) : null}
          </ul>
        </nav>
        <span className="person">{me.name}</span>
        <Button onClick={() => void signOut()}>{texts.signOut}</Button>
      </header>
      <main id="content" tabIndex={-1}>
        <Outlet />
      </main>
    </div>
  );
}
