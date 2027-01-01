import { useEffect, useState, type ReactNode } from "react";
import { useApp } from "../../app/context";
import type { Core } from "../../bridge/core";
import type { CodeHit, CodeProject, CodeSearch, ConfigFile } from "../../bridge/documents";
import { Button, Panel, Segments, Select } from "../../shared/controls";
import { Dialog } from "../../shared/Dialog";
import { formatCount } from "../../shared/format";
import { SummaryView } from "../ask/Summary";
import { useAssistant, useWork } from "../ask/use-work";
import { Working } from "../ask/Working";
import { useAnswer } from "../use-answer";
import { Source } from "./shared";

const WHAT = [
  ["definitions", "Definitions"],
  ["comments", "Comments"],
] as const;
const MADE_FOR = { rust: "Rust", node: "JavaScript or TypeScript", python: "Python" } as const;
const CONFIG: Record<string, string> = {
  package: "What the project is and needs",
  lock: "Exact versions, written by a tool",
  language: "Language settings",
  style: "Style and checks",
  build: "Building",
  test: "Tests",
  automation: "Automatic checks",
  editor: "Editor",
  git: "Git",
  environment: "May hold passwords or keys",
};
const TYPING_MS = 200;

const askMap = (core: Core) => core.codeMap();

/** Projects, and what is defined in their code. Nothing in a project is ever run. */
export function Code() {
  const { store } = useApp();
  const { helps } = useAssistant();
  const { answer, problem } = useAnswer(askMap);
  const [project, setProject] = useState("all");
  const [configs, setConfigs] = useState<{ of: CodeProject; files: ConfigFile[] } | null>(null);
  const [explained, setExplained] = useState<CodeProject | null>(null);
  if (problem) return <p className="problem">{problem}</p>;
  if (!answer) return <p className="muted">Looking for projects…</p>;
  const { projects } = answer;
  const chosen = projects.find(({ folderId }) => String(folderId) === project);
  return (
    <>
      <Search
        project={chosen?.folderId ?? null}
        choice={
          projects.length > 0 && (
            <Select
              label="Project to search in"
              value={chosen ? project : "all"}
              choices={[["all", "In all code"], ...projects.map(({ folderId, displayPath }) => [String(folderId), displayPath] as const)]}
              onChange={setProject}
            />
          )
        }
      />
      <p className="muted small">
        {`Rust, TypeScript, JavaScript and Python. ${formatCount(answer.outlined, "file")} can be searched.`}
        {answer.waiting > 0 && ` ${formatCount(answer.waiting, "file")} will follow after the next scan.`}
        {" Installed packages and build results are left out. Code is never run."}
      </p>
      <Panel title={projects.length === 0 ? "No projects found" : formatCount(projects.length, "project")}>
        {projects.map((each) => (
          <div key={each.folderId} className="spread knowledge-source">
            <div>
              <span title={each.displayPath}>{each.name}</span>
              <div className="small muted">
                {`${each.madeFor.map((one) => MADE_FOR[one]).join(", ")}, ${formatCount(each.files, "file")}, ${formatCount(each.codeFiles, "code file")}`}
              </div>
            </div>
            <div className="buttons">
              {each.configs > 0 && (
                <Button
                  small
                  aria-label={`Settings files of ${each.name}`}
                  onClick={() => void store.attempt(async () => setConfigs({ of: each, files: await store.core.codeConfigs(each.folderId) }))}
                >
                  {formatCount(each.configs, "settings file")}
                </Button>
              )}
              {helps && each.codeFiles > 0 && (
                <Button small aria-label={`Explain ${each.name}`} onClick={() => setExplained(each)}>
                  Explain
                </Button>
              )}
            </div>
          </div>
        ))}
        {projects.length === 0 && <p>A project is a folder with a file such as Cargo.toml, package.json or pyproject.toml.</p>}
        {answer.cut && <p className="small muted">There is more than this. Only a part was looked at.</p>}
      </Panel>
      {configs && (
        <Dialog wide title={`Settings files of ${configs.of.name}`} onClose={() => setConfigs(null)}>
          {configs.files.map(({ file, what }) => (
            <Source key={file.id} file={file} line={CONFIG[what] ?? null} />
          ))}
          <div className="dialog-footer">
            <Button look="main" onClick={() => setConfigs(null)}>
              Close
            </Button>
          </div>
        </Dialog>
      )}
      {explained && <Explain project={explained} onClose={() => setExplained(null)} />}
    </>
  );
}

type Found = { items: CodeHit[]; next: string | null };

function Search({ project, choice }: { project: number | null; choice: ReactNode }) {
  const { store } = useApp();
  const [text, setText] = useState("");
  const [what, setWhat] = useState<CodeSearch>("definitions");
  const [found, setFound] = useState<Found | null>(null);
  const typed = text.trim();
  useEffect(() => {
    let current = true;
    if (typed === "") return undefined;
    const timer = setTimeout(() => {
      void store.attempt(async () => {
        const { items, nextCursor } = await store.core.searchCode(typed, what, project, null);
        if (current) setFound({ items, next: nextCursor });
      });
    }, TYPING_MS);
    return () => {
      current = false;
      clearTimeout(timer);
    };
  }, [store, typed, what, project]);
  const more = () =>
    store.attempt(async () => {
      if (!found?.next) return;
      const { items, nextCursor } = await store.core.searchCode(typed, what, project, found.next);
      setFound({ items: [...found.items, ...items], next: nextCursor });
    });
  return (
    <>
      <div className="code-search">
        <input
          type="search"
          aria-label="Search code"
          placeholder={what === "definitions" ? "Name of a function, type or constant" : "Words in a comment"}
          maxLength={256}
          value={text}
          onChange={(event) => setText(event.target.value)}
        />
        <Segments label="What to look for" value={what} choices={WHAT} onChange={(next) => setWhat(next as CodeSearch)} />
        {choice}
      </div>
      {found && typed !== "" && (
        <Panel title={found.items.length === 0 ? "Nothing found" : "Found"}>
          {found.items.map((hit) => (
            <Source
              key={`${hit.file.id} ${hit.line} ${hit.text}`}
              file={hit.file}
              line={`Line ${hit.line}: ${hit.what === "comment" ? "" : `${hit.what} `}${hit.text}${hit.inside ? `, in ${hit.inside}` : ""}`}
            />
          ))}
          {found.next && (
            <Button small onClick={() => void more()}>
              Show more
            </Button>
          )}
        </Panel>
      )}
    </>
  );
}

function Explain({ project, onClose }: { project: CodeProject; onClose(): void }) {
  const { work, problem, start } = useWork();
  useEffect(() => void start({ kind: "explain", folderId: project.folderId }), [start, project.folderId]);
  return (
    <Dialog wide title={`What ${project.name} is for`} onClose={onClose}>
      <Working work={work} problem={problem} onStop={onClose} />
      {work?.result?.kind === "summary" && <SummaryView summary={work.result} model={work.model} />}
      <p className="small muted">Read from its text only. The code was not run, and files that may hold passwords were not given to the model.</p>
      <div className="dialog-footer">
        <Button look="main" onClick={onClose}>
          Close
        </Button>
      </div>
    </Dialog>
  );
}
