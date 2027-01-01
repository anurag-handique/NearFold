import { useEffect, useState } from "react";
import { useApp } from "../../app/context";
import { Button, Line, Panel } from "../../shared/controls";
import { Dialog } from "../../shared/Dialog";
import { PRODUCT_NAME } from "../../shared/product";
import { SettingLine } from "./Settings";

export function About() {
  const { store, showDialog } = useApp();
  const [about, setAbout] = useState<{ version: string; licences: boolean } | null>(null);
  const [asking, setAsking] = useState(false);
  const [answer, setAnswer] = useState<{ newer: string | null } | null>(null);

  useEffect(() => {
    let current = true;
    void store.attempt(async () => {
      const found = await store.core.getAbout();
      if (current) setAbout(found);
    });
    return () => {
      current = false;
    };
  }, [store]);

  const ask = async () => {
    setAsking(true);
    setAnswer(null);
    await store.attempt(async () => setAnswer(await store.core.checkForUpdate(true)));
    setAsking(false);
  };
  const newer = answer?.newer;

  return (
    <>
      <section className="group">
        <h2>About</h2>
        <Panel>
          <Line title={PRODUCT_NAME} detail="Free and open source, under the MIT licence or the Apache License 2.0">
            {about && `Version ${about.version}`}
          </Line>
          {about?.licences && (
            <Line title="Parts by others" detail="The licence of every part and model">
              <Button small onClick={() => showDialog({ name: "licences" })}>
                Show licences
              </Button>
            </Line>
          )}
        </Panel>
      </section>
      <section className="group">
        <h2>Updates</h2>
        <Panel>
          <Line
            title="Newer version"
            detail={
              newer
                ? `Version ${newer} is there. Installing it over this one keeps your index and settings.`
                : "Asks GitHub for the number of the newest version. GitHub sees your internet address, like any website. Nothing about this PC or your files is sent, and nothing is downloaded."
            }
          >
            <output>{asking ? "Asking…" : answer && !newer ? "None" : ""}</output>
            {newer ? (
              <Button small onClick={() => void store.attempt(() => store.core.openReleases())}>
                Open the download page
              </Button>
            ) : (
              <Button small disabled={asking} onClick={() => void ask()}>
                Check now
              </Button>
            )}
          </Line>
          <SettingLine setting="privacy.updateCheck" control="switch" />
        </Panel>
      </section>
    </>
  );
}

export function Licences({ onClose }: { onClose(): void }) {
  const { store } = useApp();
  const [text, setText] = useState("");
  useEffect(() => {
    let current = true;
    void store.attempt(async () => {
      const found = await store.core.readLicences();
      if (current) setText(found);
    });
    return () => {
      current = false;
    };
  }, [store]);
  return (
    <Dialog title="Parts by others" onClose={onClose}>
      {/* A plain text field shows a megabyte at once, and can be searched and copied. */}
      <textarea className="licences" readOnly aria-label="Licences" value={text} />
      <div className="dialog-footer">
        <Button onClick={onClose}>Close</Button>
      </div>
    </Dialog>
  );
}
