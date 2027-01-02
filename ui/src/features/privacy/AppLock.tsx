import { Fingerprint, KeyRound, Lock, Timer } from "lucide-react";
import { useEffect, useState } from "react";
import { useApp, useAppState } from "../../app/context";
import { toAppError } from "../../bridge/core";
import type { Hello } from "../../bridge/vault";
import { Button, Line, Panel, Select, Switch } from "../../shared/controls";
import { Dialog } from "../../shared/Dialog";
import { PRODUCT_NAME } from "../../shared/product";
import { SettingLine } from "../settings/Group";
import { KeyGroups, useNewPassword } from "./NewPassword";
import { SecretForm } from "./SecretForm";
import { IDLE } from "./Vault";

/** The vault needs 12, because its password keeps files safe. This one keeps people out of the window. */
export const LOCK_LETTERS = 8;

/** One line, or nothing on a PC that cannot do it. */
export function HelloLine() {
  const { store } = useApp();
  const { vault } = useAppState();
  const [hello, setHello] = useState<Hello>("none");
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    let current = true;
    store.core.getHello().then(
      (answer) => current && setHello(answer),
      () => undefined,
    );
    return () => {
      current = false;
    };
  }, [store]);
  const on = vault?.appHello ?? false;
  if (hello === "none" && !on) return null;
  if (hello === "notSetUp" && !on) {
    return (
      <Line
        icon={Fingerprint}
        title="Windows Hello is not set up on this PC"
        detail="Set it up in the settings of Windows, under Accounts, Sign-in options. Then switch it on here."
      />
    );
  }
  return (
    <Line icon={Fingerprint} title="Open with Windows Hello" detail="Your face, your fingerprint or the PIN of Windows. Your password works too.">
      <Switch
        label="Open with Windows Hello"
        value={on ? "on" : "off"}
        onChange={(value) => {
          if (busy) return;
          setBusy(true);
          void store
            .attempt(async () => {
              await store.core.setHello(value === "on");
              await store.readVault();
            })
            .finally(() => setBusy(false));
        }}
      />
    </Line>
  );
}

export function AppLock() {
  const { store, showDialog } = useApp();
  const { vault } = useAppState();
  if (!vault) return null;
  if (!vault.appLock) {
    return (
      <Panel>
        <Line
          icon={Lock}
          title={`Ask for a password to open ${PRODUCT_NAME}`}
          detail="Keeps other people out of this window. It does not encrypt the index or your files."
        >
          <Button small look="main" onClick={() => showDialog({ name: "appLock", step: "set" })}>
            Set a password…
          </Button>
        </Line>
      </Panel>
    );
  }
  return (
    <Panel>
      <Line icon={Lock} title={`${PRODUCT_NAME} asks for your password`} detail="At every start and after a time without use. It does not encrypt the index or your files.">
        <Button
          small
          onClick={() =>
            void store.attempt(async () => {
              await store.core.lockApp();
              store.reload();
            })
          }
        >
          Lock now
        </Button>
        <Button small onClick={() => showDialog({ name: "appLock", step: "remove" })}>
          Turn off…
        </Button>
      </Line>
      <Line
        icon={KeyRound}
        title="Password"
        detail={vault.sharesPassword ? `It is the password of your vault. Change it to give ${PRODUCT_NAME} its own.` : "Changing it also makes a new recovery key"}
      >
        <Button small onClick={() => showDialog({ name: "appLock", step: "change" })}>
          Change password…
        </Button>
      </Line>
      <HelloLine />
      <Line icon={Timer} title="Lock when not in use" detail="Locks the vault too">
        <Select
          label="Lock when not in use"
          value={String(vault.idleMinutes)}
          choices={IDLE}
          onChange={(value) =>
            void store.attempt(async () => {
              await store.core.setVaultIdle(Number(value));
              await store.readVault();
            })
          }
        />
      </Line>
      <SettingLine setting="privacy.lockWithWindows" detail="Locks the vault too" control="switch" />
    </Panel>
  );
}

export function AppLockDialog({ step, onClose }: { step: "set" | "change" | "remove"; onClose(): void }) {
  const { store } = useApp();
  const [key, setKey] = useState<string | null>(null);
  if (key) {
    return (
      <Dialog title="Write down the recovery key" onClose={onClose}>
        <p className="muted">{KEY_TEXT}</p>
        <KeyGroups shown={key} />
        <div className="dialog-footer">
          <Button look="main" onClick={onClose}>
            I have written it down
          </Button>
        </div>
      </Dialog>
    );
  }
  if (step === "remove") {
    return (
      <Dialog title="Stop asking for a password?" onClose={onClose}>
        <p className="muted">{`Everyone who uses this PC as you can then open ${PRODUCT_NAME}. The vault stays encrypted.`}</p>
        <SecretForm
          action="Turn off"
          onCancel={onClose}
          run={async (kind, secret) => {
            await store.core.removeAppPassword(kind, secret);
            await store.readVault();
            onClose();
          }}
        />
      </Dialog>
    );
  }
  return step === "set" ? <SetPassword onMade={setKey} onClose={onClose} /> : <ChangePassword onMade={setKey} onClose={onClose} />;
}

export const KEY_TEXT = `It opens ${PRODUCT_NAME} when you forget the password. Keep it on paper, away from this PC. It is shown only now.`;

type PasswordProps = { onMade(key: string): void; onClose(): void };

function SetPassword({ onMade, onClose }: PasswordProps) {
  const { ready, busy, fields, submit } = useFirstPassword(onMade);
  return (
    <Dialog title={`Set a password for ${PRODUCT_NAME}`} onClose={onClose}>
      <form className="secret-form" onSubmit={submit}>
        {fields}
        <div className="dialog-footer">
          <Button onClick={onClose}>Cancel</Button>
          <Button type="submit" look="main" busy={busy} disabled={!ready}>
            Set password
          </Button>
        </div>
      </form>
    </Dialog>
  );
}

/** The two fields of the first password, and what sets it. The form around them is the caller's. */
export function useFirstPassword(onMade: (key: string) => void) {
  const { store } = useApp();
  const { password, ready, fields } = useNewPassword(LOCK_LETTERS);
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  const set = async () => {
    setBusy(true);
    setProblem(null);
    try {
      const key = await store.core.setAppPassword(null, password);
      await store.readVault();
      onMade(key);
    } catch (error) {
      setProblem(toAppError(error).message);
      setBusy(false);
    }
  };
  return {
    ready: ready && !busy,
    busy,
    fields: (
      <>
        {fields(true)}
        <p className="problem" role="alert">
          {problem}
        </p>
      </>
    ),
    submit: (event: { preventDefault(): void }) => {
      event.preventDefault();
      void set();
    },
  };
}

function ChangePassword({ onMade, onClose }: PasswordProps) {
  const { store } = useApp();
  const { password, ready, fields } = useNewPassword(LOCK_LETTERS);
  return (
    <Dialog title={`Change the password of ${PRODUCT_NAME}`} onClose={onClose}>
      <p className="muted">You also get a new recovery key. The old one stops working.</p>
      <SecretForm
        action="Change password"
        ready={ready}
        onCancel={onClose}
        run={async (kind, secret) => {
          const key = await store.core.setAppPassword({ kind, secret }, password);
          await store.readVault();
          onMade(key);
        }}
      >
        {fields(false)}
      </SecretForm>
    </Dialog>
  );
}
