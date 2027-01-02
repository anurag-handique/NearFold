import { ArrowRight, Fingerprint } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { useApp } from "../../app/context";
import { toAppError } from "../../bridge/core";
import type { VaultCore } from "../../bridge/vault";
import { Button, Spinner } from "../../shared/controls";
import { Mark } from "../../shared/Mark";
import { PRODUCT_NAME } from "../../shared/product";
import { useWaves } from "../overview/Stage";
import { Avatar } from "../profile/Avatar";
import { useSecret } from "./SecretForm";
import "./vault.css";

const NAMES = { password: "Password", recovery: "Recovery key" } as const;

/**
 * All that is shown while the window is locked: who it belongs to and one field, above the blurred waves of the start
 * page. After unlocking it stays, with a spinner in place of the field, until the app has loaded and takes its place.
 */
/** With `preview`, for development, nothing is checked and any way of unlocking only leaves the page. */
export function Locked({ preview }: { preview?: () => void } = {}) {
  const { store } = useApp();
  const [lock, setLock] = useState<Awaited<ReturnType<VaultCore["getLock"]>> | null>(null);
  const [asking, setAsking] = useState(false);
  const [opening, setOpening] = useState(false);
  const [helloProblem, setHelloProblem] = useState<string | null>(null);
  const holder = useRef<HTMLDivElement>(null);
  const brand = useRef<HTMLDivElement>(null);
  const words = useRef<HTMLDivElement>(null);
  const field = useRef<HTMLInputElement>(null);
  useWaves({ holder, brand, words, soft: true });
  const { kind, other, swap, secret, setSecret, busy, problem, submit } = useSecret(async (by, typed) => {
    if (preview) return preview();
    await store.core.unlockApp(by, typed);
    await store.load();
  });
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
    if (preview) return preview();
    setAsking(true);
    setHelloProblem(null);
    try {
      await store.core.unlockWithHello();
      setOpening(true);
      await store.load();
    } catch (error) {
      setHelloProblem(toAppError(error).message);
    }
    setAsking(false);
    setOpening(false);
  };
  const waits = busy || opening;
  useEffect(() => {
    // A hidden field loses the focus. After a wrong password the person can type again at once.
    if (!waits) field.current?.focus();
  }, [waits]);
  const name = lock?.who?.name;
  return (
    <main className="stage locked-page">
      <div ref={holder} className="stage-picture" />
      <div className="locked">
        <div ref={brand} className="locked-who">
          {lock?.who ? <Avatar who={lock.who} size="large" /> : <Mark />}
        </div>
        <div ref={words} className="locked-words" data-opening={waits || undefined}>
          {name && <p className="locked-name">{name}</p>}
          <h1 className={name && "hidden"}>{`${PRODUCT_NAME} is locked`}</h1>
          <output className="locked-opening">
            {waits && (
              <>
                <Spinner />
                {`Opening ${PRODUCT_NAME}…`}
              </>
            )}
          </output>
          <form
            className="locked-field"
            onSubmit={(event) => {
              event.preventDefault();
              setHelloProblem(null);
              void submit();
            }}
          >
            <input
              ref={field}
              type={kind === "password" ? "password" : "text"}
              value={secret}
              aria-label={NAMES[kind]}
              placeholder={NAMES[kind]}
              autoComplete={kind === "password" ? "current-password" : "off"}
              spellCheck={false}
              onChange={(event) => setSecret(event.target.value)}
            />
            <Button type="submit" look="main" icon={ArrowRight} disabled={waits || asking || secret === ""} aria-label="Unlock" title="Unlock" />
          </form>
          <p className="problem" role="alert">
            {helloProblem ?? problem}
          </p>
          {preview && <p className="small muted">A preview. Nothing is checked. Escape goes back.</p>}
          {lock?.sharesPassword && <p className="small muted">It opens with the password of your vault.</p>}
          <div className="locked-ways">
            {lock?.hello && (
              <Button look="link" icon={Fingerprint} disabled={asking} onClick={() => void withHello()}>
                Use Windows Hello
              </Button>
            )}
            <Button
              look="link"
              onClick={() => {
                swap();
                field.current?.focus();
              }}
            >
              {other === "recovery" ? "Use the recovery key" : "Use the password"}
            </Button>
          </div>
        </div>
      </div>
    </main>
  );
}
