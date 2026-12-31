import { useCallback, useEffect, useRef, useState } from "react";
import { useApp, useAppState, type VaultStep } from "../../app/context";
import { toAppError, type Core } from "../../bridge/core";
import type { FileRow } from "../../bridge/types";
import type { AddReport, VaultItem } from "../../bridge/vault";
import { Button, Progress } from "../../shared/controls";
import { Dialog } from "../../shared/Dialog";
import { Confirm } from "../dialogs/Confirm";
import { useAnswer } from "../use-answer";
import { SecretField, SecretForm } from "./SecretForm";
import "./vault.css";

const MIN_PASSWORD = 12;

export function VaultDialog({ step, onClose }: { step: VaultStep; onClose(): void }) {
  const { store } = useApp();
  switch (step.do) {
    case "make":
      return <Make onClose={onClose} />;
    case "unlock":
      return (
        <Dialog title="Unlock the vault" onClose={onClose}>
          <Unlock onDone={onClose} onCancel={onClose} />
        </Dialog>
      );
    case "password":
      return <ChangePassword onClose={onClose} />;
    case "recovery":
      return <NewKey onClose={onClose} />;
    case "add":
      return <Add file={step.file} onClose={onClose} />;
    case "read":
      return <Read item={step.item} onClose={onClose} />;
    case "remove":
      return (
        <Confirm
          title={`Delete ${step.item.name} from the vault?`}
          text="Deletes the encrypted copy for good. If you removed the original, save a copy first, or the file is gone."
          action="Delete from the vault"
          run={async () => {
            await store.core.removeFromVault(step.item.id);
            await store.readVault();
          }}
          onClose={onClose}
        />
      );
    case "forget":
      return (
        <Confirm
          title="Forget where the vault is?"
          text="Nothing in the vault changes. You can open it again with “Open an existing vault”."
          action="Forget it"
          look="main"
          run={async () => {
            await store.core.forgetVault();
            await store.readVault();
          }}
          onClose={onClose}
        />
      );
  }
}

function Unlock({ onDone, onCancel }: { onDone(): void; onCancel(): void }) {
  const { store } = useApp();
  return (
    <SecretForm
      action="Unlock"
      onCancel={onCancel}
      run={async (kind, secret) => {
        await store.core.unlockVault(kind, secret);
        await store.readVault();
        onDone();
      }}
    />
  );
}

function useNewPassword() {
  const [first, setFirst] = useState("");
  const [again, setAgain] = useState("");
  const long = [...first].length >= MIN_PASSWORD;
  const fields = (focus: boolean) => (
    <>
      <SecretField isNew focus={focus} label={`New password, ${MIN_PASSWORD} letters or more`} value={first} onChange={setFirst} />
      <SecretField isNew label="The same password again" value={again} onChange={setAgain} />
      {again !== "" && first !== again && <p className="small muted">The two are not the same yet.</p>}
      {first !== "" && !long && <p className="small muted">Several words are easier to remember than a short, difficult password.</p>}
    </>
  );
  return { password: first, ready: long && first === again, fields };
}

function Make({ onClose }: { onClose(): void }) {
  const { store } = useApp();
  const { password, ready, fields } = useNewPassword();
  const [key, setKey] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  if (key) return <RecoveryKey shown={key} onClose={onClose} />;
  const make = async () => {
    setBusy(true);
    setProblem(null);
    try {
      const made = await store.core.createVault(password);
      await store.readVault();
      setKey(made);
    } catch (error) {
      setProblem(toAppError(error).message);
    }
    setBusy(false);
  };
  return (
    <Dialog title="Make a vault" onClose={onClose}>
      <form
        className="secret-form"
        onSubmit={(event) => {
          event.preventDefault();
          void make();
        }}
      >
        <p className="muted">
          A vault is a new folder with encrypted copies. There is no way in without the password or the recovery key, which you see next. If you
          lose both, the files in it are gone. Nobody can reset them.
        </p>
        {fields(true)}
        <p className="problem" role="alert">
          {problem}
        </p>
        <div className="dialog-footer">
          <Button onClick={onClose}>Cancel</Button>
          <Button type="submit" look="main" disabled={!ready || busy}>
            Choose where to make it
          </Button>
        </div>
      </form>
    </Dialog>
  );
}

/** The groups the person types back, counted from 0. */
const ASKED = [1, 6] as const;

/** Shown once. Two groups are typed back before the vault takes files. */
function RecoveryKey({ shown, onClose }: { shown: string; onClose(): void }) {
  const { store } = useApp();
  const [written, setWritten] = useState(false);
  const [typed, setTyped] = useState(["", ""]);
  const [problem, setProblem] = useState<string | null>(null);
  const groups = shown.split("-");
  const same = (at: number, group: number) => typed[at]?.trim().toUpperCase() === groups[group];
  const check = async () => {
    if (!ASKED.every((group, at) => same(at, group))) {
      setProblem("That is not what the key says. Look at your note again.");
      return;
    }
    try {
      await store.core.confirmRecovery(shown);
      await store.readVault();
      onClose();
    } catch (error) {
      setProblem(toAppError(error).message);
    }
  };
  if (!written) {
    return (
      <Dialog title="Write down the recovery key" onClose={onClose}>
        <p className="muted">
          It opens the vault when you forget the password, so keep it on paper and away from this PC. It is shown only now. The vault takes no files until
          you have typed two parts of it back.
        </p>
        <ol className="recovery-key" aria-label="Recovery key">
          {groups.map((group, at) => (
            <li key={`${at + 1} ${group}`}>
              <span className="small muted">{at + 1}</span>
              {group}
            </li>
          ))}
        </ol>
        <div className="dialog-footer">
          <Button look="main" onClick={() => setWritten(true)}>
            I have written it down
          </Button>
        </div>
      </Dialog>
    );
  }
  return (
    <Dialog title="Check your note" onClose={onClose}>
      <form
        className="secret-form"
        onSubmit={(event) => {
          event.preventDefault();
          void check();
        }}
      >
        {ASKED.map((group, at) => (
          <SecretField
            key={group}
            focus={at === 0}
            kind="recovery"
            label={`Part ${group + 1} of the recovery key`}
            value={typed[at] ?? ""}
            onChange={(value) => setTyped(typed.map((before, other) => (other === at ? value : before)))}
          />
        ))}
        <p className="problem" role="alert">
          {problem}
        </p>
        <div className="dialog-footer">
          <Button onClick={() => setWritten(false)}>Show it again</Button>
          <Button type="submit" look="main" disabled={typed.includes("")}>
            Finish
          </Button>
        </div>
      </form>
    </Dialog>
  );
}

function NewKey({ onClose }: { onClose(): void }) {
  const { store } = useApp();
  const [key, setKey] = useState<string | null>(null);
  if (key) return <RecoveryKey shown={key} onClose={onClose} />;
  return (
    <Dialog title="Make a new recovery key?" onClose={onClose}>
      <p className="muted">The old one stops working. Copies of the vault folder that you made before still open with the old one.</p>
      <SecretForm
        passwordOnly
        action="Make a new one"
        onCancel={onClose}
        run={async (_, password) => {
          const made = await store.core.newRecoveryKey(password);
          await store.readVault();
          setKey(made);
        }}
      />
    </Dialog>
  );
}

function ChangePassword({ onClose }: { onClose(): void }) {
  const { store } = useApp();
  const { password, ready, fields } = useNewPassword();
  return (
    <Dialog title="Change the password" onClose={onClose}>
      <p className="muted">Copies of the vault folder that you made before still open with the old password.</p>
      <SecretForm
        action="Change password"
        ready={ready}
        onCancel={onClose}
        run={async (kind, secret) => {
          await store.core.changeVaultPassword(kind, secret, password);
          await store.readVault();
          store.notify("info", "The password was changed.");
          onClose();
        }}
      >
        {fields(false)}
      </SecretForm>
    </Dialog>
  );
}

type Added = AddReport["added"][number];

/** Encrypts and checks a copy. Only then, and as a step of its own, it offers to delete the original. */
function Add({ file, onClose }: { file: FileRow; onClose(): void }) {
  const { store } = useApp();
  const { vault } = useAppState();
  const [added, setAdded] = useState<Added | null>(null);
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  const open = useRef(true);
  useEffect(() => {
    open.current = true;
    return () => {
      open.current = false;
    };
  }, []);
  useEffect(() => {
    if (!busy) return;
    const timer = setInterval(() => void store.readVault().catch(() => undefined), 300);
    return () => clearInterval(timer);
  }, [store, busy]);

  if (vault?.state === "missing") {
    return (
      <Dialog title="The vault is not there" onClose={onClose}>
        <p className="muted">Connect its drive, or choose its folder on the Privacy screen.</p>
        <div className="dialog-footer">
          <Button look="main" onClick={onClose}>
            Close
          </Button>
        </div>
      </Dialog>
    );
  }
  if (vault?.state !== "open") {
    return (
      <Dialog title="Unlock the vault first" onClose={onClose}>
        <Unlock onDone={() => undefined} onCancel={onClose} />
      </Dialog>
    );
  }
  if (added) return <RemoveOriginal added={added} onClose={onClose} />;

  const add = async () => {
    setBusy(true);
    setProblem(null);
    try {
      const report = await store.core.addToVault([file.id]);
      await store.readVault();
      const [first] = report.added;
      if (first) setAdded(first);
      else if (!report.cancelled) setProblem(report.failed[0]?.reason ?? "It was not added.");
    } catch (error) {
      setProblem(toAppError(error).message);
    }
    if (open.current) setBusy(false);
  };
  const stop = () => void store.attempt(() => store.core.cancelVaultWork());
  const work = vault.work;
  return (
    <Dialog title={`Put ${file.name} in the vault?`} onClose={() => (busy ? stop() : onClose())}>
      <p className="muted">Makes an encrypted copy and checks it. The original stays where it is. After that you can choose to delete it.</p>
      {busy && <Progress label="Encrypting" paused={false} share={work && work.total > 0 ? work.done / work.total : undefined} />}
      <p className="problem" role="alert">
        {problem}
      </p>
      <div className="dialog-footer">
        <Button onClick={busy ? stop : onClose}>{busy ? "Stop" : "Cancel"}</Button>
        <Button look="main" disabled={busy} onClick={() => void add()}>
          Put in the vault
        </Button>
      </div>
    </Dialog>
  );
}

function RemoveOriginal({ added, onClose }: { added: Added; onClose(): void }) {
  const { store } = useApp();
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  const remove = async () => {
    setBusy(true);
    setProblem(null);
    try {
      await store.core.removeOriginal(added.itemId, added.fileId);
      store.filesChanged();
      store.notify("info", "The original was deleted. Its encrypted copy is in the vault.");
      onClose();
    } catch (error) {
      setProblem(toAppError(error).message);
      setBusy(false);
    }
  };
  return (
    <Dialog title="The copy is in the vault. Delete the original?" onClose={onClose}>
      <p>
        <span className="path">{added.path}</span>
      </p>
      <p className="muted">
        This deletes it for good, not to the Recycle Bin. Nearfold reads the encrypted copy once more first, and then also forgets the text, tags and notes of
        this file.
      </p>
      {added.synced && <p>This folder looks like one that is copied to a cloud service. That service may keep the file and its older versions.</p>}
      <p className="muted">
        Other copies can still exist: in backups, File History, e-mail, the Recycle Bin, or parts of the drive that were not written over yet. Encrypting the
        whole drive protects against that.
      </p>
      <p className="problem" role="alert">
        {problem}
      </p>
      <div className="dialog-footer">
        <Button disabled={busy} onClick={onClose}>
          Keep the original
        </Button>
        <Button look="danger" disabled={busy} onClick={() => void remove()}>
          Delete the original
        </Button>
      </div>
    </Dialog>
  );
}

function Read({ item, onClose }: { item: VaultItem; onClose(): void }) {
  const ask = useCallback((core: Core) => core.readVaultText(item.id), [item.id]);
  const { answer, problem } = useAnswer(ask);
  return (
    <Dialog wide title={item.name} onClose={onClose}>
      {problem && <p className="problem">{problem}</p>}
      {!answer && !problem && <p className="muted">Reading…</p>}
      {answer && answer.text === null && <p>Only plain text can be shown here. Save a copy to open this file in another program.</p>}
      {answer?.text != null && (
        // oxlint-disable-next-line jsx-a11y/no-noninteractive-tabindex -- it scrolls, so the keyboard has to reach it
        <pre className="vault-text" tabIndex={0}>
          {answer.text}
        </pre>
      )}
      {answer?.cut && <p className="small muted">Only the start is shown.</p>}
      <div className="dialog-footer">
        <Button look="main" onClick={onClose}>
          Done
        </Button>
      </div>
    </Dialog>
  );
}
