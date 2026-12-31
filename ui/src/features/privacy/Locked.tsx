import { Lock } from "lucide-react";
import { useApp } from "../../app/context";
import { PRODUCT_NAME } from "../../shared/product";
import { SecretForm } from "./SecretForm";

/** All that is shown while the window is locked. */
export function Locked() {
  const { store } = useApp();
  return (
    <main className="alone">
      <div className="locked">
        <Lock className="icon" aria-hidden />
        <h1>{`${PRODUCT_NAME} is locked`}</h1>
        <p className="muted">It opens with the password of your vault.</p>
        <SecretForm
          action="Unlock"
          run={async (kind, secret) => {
            await store.core.unlockApp(kind, secret);
            store.reload();
          }}
        />
      </div>
    </main>
  );
}
