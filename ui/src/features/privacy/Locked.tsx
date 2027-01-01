import { Fingerprint, Lock } from "lucide-react";
import { useEffect, useState } from "react";
import { useApp } from "../../app/context";
import { toAppError } from "../../bridge/core";
import type { VaultCore } from "../../bridge/vault";
import { Button } from "../../shared/controls";
import { PRODUCT_NAME } from "../../shared/product";
import { Avatar } from "../profile/Avatar";
import { SecretForm } from "./SecretForm";

/** All that is shown while the window is locked. */
export function Locked() {
  const { store } = useApp();
  const [lock, setLock] = useState<Awaited<ReturnType<VaultCore["getLock"]>> | null>(null);
  const [asking, setAsking] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  useEffect(() => {
    let current = true;
    // Without an answer the password still works.
    store.core.getLock().then(
      (answer) => current && setLock(answer),
      () => undefined,
    );
    return () => {
      current = false;
    };
  }, [store]);
  const withHello = async () => {
    setAsking(true);
    setProblem(null);
    try {
      await store.core.unlockWithHello();
      store.reload();
    } catch (error) {
      setProblem(toAppError(error).message);
      setAsking(false);
    }
  };
  return (
    <main className="alone">
      <div className="locked">
        {lock?.who ? <Avatar who={lock.who} size="large" /> : <Lock className="icon" aria-hidden />}
        {lock?.who?.name && <p className="locked-name">{lock.who.name}</p>}
        <h1>{`${PRODUCT_NAME} is locked`}</h1>
        {lock?.sharesPassword && <p className="muted">It opens with the password of your vault.</p>}
        {lock?.hello && (
          <>
            <Button icon={Fingerprint} disabled={asking} onClick={() => void withHello()}>
              Use Windows Hello
            </Button>
            {problem && (
              <p className="problem" role="alert">
                {problem}
              </p>
            )}
          </>
        )}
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
