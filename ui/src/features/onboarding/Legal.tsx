import { Ban, Copy, Database, FolderCheck, PackageOpen, Scale, ShieldCheck, WifiOff } from "lucide-react";
import { useEffect, useState } from "react";
import { useApp, useAppState } from "../../app/context";
import { Button, Line, Panel } from "../../shared/controls";
import { Dialog } from "../../shared/Dialog";
import { PRODUCT_NAME } from "../../shared/product";

/** The version, or null until it is known. Nobody needs a message when it cannot be read. */
function useAbout() {
  const { store } = useApp();
  const [about, setAbout] = useState<{ version: string; licences: boolean } | null>(null);
  useEffect(() => {
    let current = true;
    store.core.getAbout().then(
      (found) => current && setAbout(found),
      () => undefined,
    );
    return () => {
      current = false;
    };
  }, [store]);
  return about;
}

/** What people look for at the foot of a first page. */
export function LegalLinks() {
  const { showDialog } = useApp();
  const about = useAbout();
  return (
    <div className="legal small muted">
      {about && <span>{`Version ${about.version}`}</span>}
      <Button look="link" onClick={() => showDialog({ name: "privacyNotice" })}>
        Privacy
      </Button>
      <Button look="link" onClick={() => showDialog({ name: "licenceNotice" })}>
        Licence
      </Button>
    </div>
  );
}

/** Each line is something the app does, as docs/NETWORK.md and docs/THREAT-MODEL.md describe it. Change them together. */
export function PrivacyNotice({ onClose }: { onClose(): void }) {
  const { ai, voice } = useAppState();
  return (
    <Dialog title={`Privacy in ${PRODUCT_NAME}`} onClose={onClose}>
      <p className="muted">Your files, their names and their contents are never sent from this PC.</p>
      <Panel>
        <Line icon={FolderCheck} title="You choose what is read" detail={`${PRODUCT_NAME} accesses only the folders you approve`} />
        <Line icon={Ban} title="No account, tracking or usage reports" detail={`${PRODUCT_NAME} collects no information about you`} />
        <Line
          icon={WifiOff}
          title="Works offline"
          detail={`The internet is used only at your request: to check for a new version${ai || voice ? ", or to download an AI or speech model" : ""}`}
        />
        <Line
          icon={Database}
          title="Your index stays here"
          detail="It is not encrypted, so anyone with access to your user account can read it. You can delete it at any time."
        />
      </Panel>
      <div className="dialog-footer">
        <Button look="main" onClick={onClose}>
          Close
        </Button>
      </div>
    </Dialog>
  );
}

export function LicenceNotice({ onClose }: { onClose(): void }) {
  const { showDialog } = useApp();
  const about = useAbout();
  return (
    <Dialog title="Licence" onClose={onClose}>
      <p className="muted">{`${PRODUCT_NAME} is free and open source, under the MIT licence or the Apache License 2.0, as you prefer.`}</p>
      <Panel>
        <Line icon={ShieldCheck} title="Free to use" detail="At home and at work, with no payment or registration" />
        <Line icon={Copy} title="Free to change and share" detail="Keep the copyright and licence notices with every copy" />
        <Line icon={Scale} title="Provided as is" detail="Without a warranty of any kind, as both licences state" />
        {about?.licences && (
          <Line icon={PackageOpen} title="Parts by others" detail="The licence of every part and model">
            <Button look="link" aria-label="Show the licences of parts by others" onClick={() => showDialog({ name: "licences" })}>
              Show
            </Button>
          </Line>
        )}
      </Panel>
      <div className="dialog-footer">
        <Button look="main" onClick={onClose}>
          Close
        </Button>
      </div>
    </Dialog>
  );
}
