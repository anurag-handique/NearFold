import { FileLock2, KeyRound, Lock, LockOpen, Timer, TriangleAlert, Vault as VaultIcon } from "lucide-react";
import { useEffect } from "react";
import { useApp, useAppState } from "../../app/context";
import type { VaultStep } from "../../app/context";
import { Button, Line, Panel, Progress, Select, Switch } from "../../shared/controls";
import { formatCount, formatSize } from "../../shared/format";
import { PRODUCT_NAME } from "../../shared/product";

const IDLE = [
  ["5", "After 5 minutes"],
  ["10", "After 10 minutes"],
  ["30", "After 30 minutes"],
  ["60", "After an hour"],
  ["0", "Never"],
] as const;

export function Vault() {
  const { store, showDialog } = useApp();
  const { vault } = useAppState();
  const busy = Boolean(vault?.work);
  useEffect(() => {
    if (!busy) return;
    const timer = setInterval(() => void store.checkLock(), 500);
    return () => clearInterval(timer);
  }, [store, busy]);
  if (!vault) return null;
  const act = (step: VaultStep) => () => showDialog({ name: "vault", step });
  /** Does it, and shows what the vault is like then. */
  const change = (action: () => Promise<unknown>) => () =>
    void store.attempt(async () => {
      try {
        await action();
      } finally {
        await store.readVault();
      }
    });
  const { state, folder, items, work } = vault;
  const place = <span className="path">{folder}</span>;

  if (state === "none") {
    return (
      <Panel title="Vault">
        <Line
          icon={VaultIcon}
          title="Encrypted copies of files you choose"
          detail="Only your password or a recovery key opens them. It can’t protect a PC that harmful software already controls."
        >
          <Button onClick={change(() => store.core.chooseVault())}>Open an existing vault…</Button>
          <Button look="main" onClick={act({ do: "make" })}>
            Make a vault…
          </Button>
        </Line>
      </Panel>
    );
  }
  if (state === "missing") {
    return (
      <Panel title="Vault">
        <Line icon={TriangleAlert} title="The folder of the vault is not there" detail={place}>
          <Button onClick={act({ do: "forget" })}>Forget it…</Button>
          <Button onClick={change(() => store.core.chooseVault())}>Choose its folder…</Button>
        </Line>
      </Panel>
    );
  }
  if (state === "locked") {
    return (
      <Panel title="Vault">
        <Line icon={Lock} title="The vault is locked" detail={place}>
          <Button onClick={act({ do: "forget" })}>Forget it…</Button>
          <Button look="main" onClick={act({ do: "unlock" })}>
            Unlock…
          </Button>
        </Line>
      </Panel>
    );
  }
  return (
    <Panel title="Vault">
      <Line icon={LockOpen} title={`The vault is open, ${formatCount(items.length, "file")}`} detail={place}>
        <Button onClick={change(() => store.core.lockVault())}>Lock</Button>
      </Line>
      {vault.older && (
        <Line
          icon={TriangleAlert}
          title="Some files may be missing from this list"
          detail="The newest list in the vault is damaged, so an older one is shown. If you have a copy of the vault folder, open that."
        />
      )}
      {work && (
        <Line
          title={`${work.count > 1 ? `File ${work.number} of ${work.count}: ` : ""}${work.name}`}
          detail={<Progress label={work.name} paused={false} share={work.total > 0 ? work.done / work.total : undefined} />}
        >
          <Button onClick={() => void store.attempt(() => store.core.cancelVaultWork())}>Stop</Button>
        </Line>
      )}
      {items.length === 0 && vault.confirmed && !work && (
        <Line title="No files yet" detail="Select a file in Files and choose “Put in the vault…”." />
      )}
      {items.map((item) => (
        <Line
          key={item.id}
          icon={item.there ? FileLock2 : TriangleAlert}
          title={item.name}
          detail={item.there ? <span className="path">{`${formatSize(item.size)}, from ${item.from}`}</span> : "Its encrypted file is missing from the vault folder"}
        >
          {item.there && (
            <>
              <Button small aria-label={`Show the text of ${item.name}`} onClick={act({ do: "read", item })}>
                Show text
              </Button>
              <Button
                small
                aria-label={`Save a copy of ${item.name}`}
                title="The copy is not encrypted"
                onClick={change(async () => {
                  const saved = await store.core.saveVaultCopy(item.id);
                  if (saved) store.notify("info", `Saved, not encrypted: ${saved}`);
                })}
              >
                Save a copy…
              </Button>
            </>
          )}
          <Button small aria-label={`Delete ${item.name} from the vault`} onClick={act({ do: "remove", item })}>
            Delete…
          </Button>
        </Line>
      ))}
      <Line
        icon={vault.confirmed ? KeyRound : TriangleAlert}
        title={vault.confirmed ? "Password and recovery key" : "The recovery key is not written down yet"}
        detail={vault.confirmed ? "The recovery key can’t be shown again. A new one ends the old one." : "Make a new one and write it down. Files can go in after that."}
      >
        <Button onClick={act({ do: "password" })}>Change password…</Button>
        <Button look={vault.confirmed ? "normal" : "main"} onClick={act({ do: "recovery" })}>
          New recovery key…
        </Button>
      </Line>
      <Line icon={Timer} title="Lock when not in use" detail={`When nobody has used ${PRODUCT_NAME} for this long`}>
        <Select
          label="Lock when not in use"
          value={String(vault.idleMinutes)}
          choices={IDLE}
          onChange={(value) => change(() => store.core.setVaultIdle(Number(value)))()}
        />
      </Line>
      <Line
        icon={Lock}
        title={`Lock ${PRODUCT_NAME} too`}
        detail="Asks for the vault’s password at every start and after that time. It is only a lock screen: the index and your other files are not encrypted."
      >
        {vault.appLock && (
          <Button
            onClick={() =>
              void store.attempt(async () => {
                await store.core.lockApp();
                store.reload();
              })
            }
          >
            Lock now
          </Button>
        )}
        <Switch
          label={`Lock ${PRODUCT_NAME} too`}
          value={vault.appLock ? "on" : "off"}
          onChange={(value) => change(() => store.core.setAppLock(value === "on"))()}
        />
      </Line>
    </Panel>
  );
}
