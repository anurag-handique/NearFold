import { Bell, FolderSymlink, Pencil, Plus, TriangleAlert, Zap } from "lucide-react";
import { useEffect, useState, type ReactNode } from "react";
import { useApp } from "../../app/context";
import type { Core } from "../../bridge/core";
import type { FileRule, RuleAction, RuleSuggestions } from "../../bridge/types";
import { Button, Line, Message, Panel, Progress, Switch } from "../../shared/controls";
import { formatCount } from "../../shared/format";
import { Dialog } from "../../shared/Dialog";
import { FileIcon } from "../../shared/file-types";
import { Confirm } from "../dialogs/Confirm";
import { useFileActions } from "../files/use-file-actions";
import { useAnswer } from "../use-answer";
import { Preview, Result } from "./Organise";
import { Matches, RuleForm, usePreview } from "./RuleForm";

const askRules = (core: Core) => core.listRules();

const ICONS: Record<RuleAction["kind"], typeof Zap> = { move: FolderSymlink, rename: Pencil, tell: Bell };

type Open = { kind: "form"; rule: FileRule | null } | { kind: "on" | "delete"; rule: FileRule };

/** The person's own rules. They only suggest: what they find is approved like any other plan. */
export function Rules({ head }: { head: ReactNode }) {
  const { store } = useApp();
  const { answer, problem, retry } = useAnswer(askRules);
  const [dialog, setDialog] = useState<Open | null>(null);
  const [found, setFound] = useState<RuleSuggestions | null>(null);
  const [started, setStarted] = useState<number | null>(null);
  const [looking, setLooking] = useState(false);

  const back = () => {
    setFound(null);
    setStarted(null);
    retry();
  };
  const look = async (rootId: number) => {
    setLooking(true);
    await store.attempt(async () => setFound(await store.core.getRuleSuggestions(rootId)));
    setLooking(false);
  };

  if (started !== null) return <Result jobId={started} onDone={back} />;
  if (found) return <Found found={found} onBack={back} onStarted={setStarted} />;

  const rules = answer?.rules ?? [];
  const close = () => {
    setDialog(null);
    retry();
  };
  return (
    <div className="page">
      {head}
      <div className="spread">
        <p className="muted">Rules look at new files after a scan and only suggest. Nothing moves until you approve it.</p>
        <Button look="main" icon={Plus} onClick={() => setDialog({ kind: "form", rule: null })}>
          New rule
        </Button>
      </div>
      {answer !== null && answer.lost > 0 && (
        <p className="band">
          <TriangleAlert className="icon" aria-hidden />
          <span>{`${formatCount(answer.lost, "saved rule")} could not be read and will be gone after the next change here.`}</span>
        </p>
      )}
      {problem ? (
        <Panel>
          <Message icon={TriangleAlert} tone="warning" title="The rules could not be read" text={problem}>
            <Button onClick={retry}>Try again</Button>
          </Message>
        </Panel>
      ) : rules.length === 0 ? (
        <Panel>
          <Message icon={Zap} title="No rules yet" text="A rule can suggest a folder or a name for new files, or only tell you about them." />
        </Panel>
      ) : (
        <Panel>
          {rules.map((rule) => (
            <Line
              key={rule.id}
              icon={ICONS[rule.choices.action.kind]}
              title={rule.choices.name}
              detail={
                <>
                  {rule.text}
                  {rule.problems.length > 0 && <span className="warning">{` ${rule.problems.join(" ")}`}</span>}
                  {rule.circle.length > 0 && (
                    <span className="warning">{` Could send files round and round together with: ${rule.circle.join(", ")}.`}</span>
                  )}
                </>
              }
            >
              <Button look="link" aria-label={`Edit ${rule.choices.name}`} onClick={() => setDialog({ kind: "form", rule })}>
                Edit
              </Button>
              <Button look="link" aria-label={`Delete ${rule.choices.name}`} onClick={() => setDialog({ kind: "delete", rule })}>
                Delete
              </Button>
              <Switch
                label={`Use ${rule.choices.name}`}
                value={rule.on ? "on" : "off"}
                onChange={(next) => {
                  if (next === "on") setDialog({ kind: "on", rule });
                  else void store.attempt(() => store.core.turnRuleOff(rule.id)).then(retry);
                }}
              />
            </Line>
          ))}
        </Panel>
      )}
      {answer && answer.roots.length > 0 && (
        <Panel title="Suggestions">
          {answer.roots.map((root) => (
            <Line key={root.id} title={<span className="path">{root.displayPath}</span>} detail="New files here since a rule was turned on">
              <Button disabled={looking} aria-label={`Show suggestions for ${root.displayPath}`} onClick={() => void look(root.id)}>
                Show suggestions
              </Button>
            </Line>
          ))}
        </Panel>
      )}
      {dialog?.kind === "form" && <RuleForm rule={dialog.rule} onClose={close} />}
      {dialog?.kind === "on" && <TurnOn rule={dialog.rule} onClose={close} />}
      {dialog?.kind === "delete" && (
        <Confirm
          title={`Delete ${dialog.rule.choices.name}?`}
          text="Only the rule is deleted. No file is changed."
          action="Delete rule"
          run={() => store.core.deleteRule(dialog.rule.id)}
          onClose={close}
        />
      )}
    </div>
  );
}

/** A rule is only turned on after a look at what it would have done with the files that are there. */
function TurnOn({ rule, onClose }: { rule: FileRule; onClose(): void }) {
  const { store } = useApp();
  const { preview, problem, busy, show } = usePreview();
  const [failed, setFailed] = useState<string | null>(null);
  // oxlint-disable-next-line react/exhaustive-effect-dependencies -- once, when the dialog opens
  useEffect(() => void show(rule.choices), []);
  const ready = preview !== null && !preview.cancelled;
  return (
    <Dialog wide title={`Turn on ${rule.choices.name}?`} onClose={onClose}>
      <p className="muted">{`${rule.text} It only looks at files that are new from now on. These are the files it would match today.`}</p>
      {busy && <Progress label="Looking for matches" paused={false} />}
      {preview && <Matches preview={preview} />}
      <p className="problem" role="alert">
        {problem ?? failed}
      </p>
      <div className="dialog-footer">
        <Button onClick={onClose}>Cancel</Button>
        <Button
          look="main"
          disabled={!ready}
          onClick={() => {
            if (!preview) return;
            store.core.turnRuleOn(rule.id, preview.id).then(onClose, (error: unknown) => setFailed(store.explain(error).message));
          }}
        >
          Turn on
        </Button>
      </div>
    </Dialog>
  );
}

type FoundProps = { found: RuleSuggestions; onBack(): void; onStarted(jobId: number): void };

function Found({ found, onBack, onStarted }: FoundProps) {
  const { store } = useApp();
  const { plan, files, told } = found;
  const all = [...files.map((file) => file.fileId), ...told.map((one) => one.file.id)];
  const clear = async () => {
    if (await store.attempt(() => store.core.dismissRuleFiles(all))) onBack();
  };
  const extra = (
    <>
      {found.broken.length > 0 && (
        <p className="band">
          <TriangleAlert className="icon" aria-hidden />
          <span>{`Not used, because they cannot work now: ${found.broken.join(", ")}.`}</span>
        </p>
      )}
      {found.unknown > 0 && (
        <p className="muted">{`${formatCount(found.unknown, "file")} left out, because the text a rule asks about has not been read yet.`}</p>
      )}
      {told.length > 0 && (
        <Panel title="Your rules noticed">
          {told.map((one) => (
            <Told key={`${one.file.id} ${one.rule}`} {...one} />
          ))}
        </Panel>
      )}
      {all.length > 0 && (
        <p>
          <Button look="link" onClick={() => void clear()}>
            Clear these suggestions
          </Button>
        </p>
      )}
    </>
  );
  if (plan.items.length > 0) {
    return (
      <Preview
        title="Suggested by your rules"
        note={(item) => files[item.number]?.rule ?? ""}
        plan={plan}
        extra={extra}
        onCancel={onBack}
        onApprove={(numbers) =>
          store.attempt(async () => {
            const job = await store.core.approveMoves(plan.id, numbers);
            store.follow(job);
            onStarted(job.id);
          })
        }
      />
    );
  }
  return (
    <div className="page">
      <h1>Suggested by your rules</h1>
      {told.length === 0 && (
        <Panel>
          <Message icon={Zap} title="No suggestions now" text="No new file in this folder matches a rule that is on." />
        </Panel>
      )}
      {extra}
      <div className="buttons">
        <Button onClick={onBack}>Back</Button>
      </div>
    </div>
  );
}

function Told({ rule, file }: RuleSuggestions["told"][number]) {
  const actions = useFileActions();
  return (
    <Line
      mark={<FileIcon extension={file.extension} />}
      title={<span className="path">{file.name}</span>}
      detail={
        <>
          {`${rule}: `}
          <span className="path">{file.displayFolder}</span>
        </>
      }
    >
      <Button look="link" aria-label={`Show ${file.name} in its folder`} onClick={() => void actions.reveal(file)}>
        Show in folder
      </Button>
    </Line>
  );
}
