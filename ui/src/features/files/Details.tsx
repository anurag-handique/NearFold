import { Bookmark, ChevronDown, ChevronRight, Star, Tag, X } from "lucide-react";
import { Fragment, useEffect, useState } from "react";
import { useApp, useAppState, useFormats, useSetting } from "../../app/context";
import type { FileDetails, FileRow } from "../../bridge/types";
import { Button } from "../../shared/controls";
import { FileIcon, fileTypeName } from "../../shared/file-types";
import { formatCount, formatDateTime, formatSize } from "../../shared/format";
import { pathParts } from "../../shared/paths";
import { skipReason } from "../scan-text";
import { useAssistant } from "../ask/use-work";
import { Preview } from "./Preview";
import { MB } from "./query";
import { SmallPicture } from "./SmallPicture";
import { hasPicture } from "./view";
import { TranscribeButton } from "./Transcribe";
import { useFileActions } from "./use-file-actions";

/** Holding an arrow key passes many files. Only the one it stops on is worth asking about. */
const SETTLE_MS = 80;
/** Pixels on the longest side, enough for the usual width of the pane. */
const PICTURE = 512;

type DetailsProps = {
  file: FileRow;
  /** What was searched for inside files, and the place that was chosen. */
  found?: { text: string; passageId: number };
  /** Whether the text was asked for, when it does not show by itself. */
  peek?: { on: boolean; set(on: boolean): void };
  /** Shows what is inside an archive. */
  onLookInside(file: FileRow): void;
  onClose: (() => void) | undefined;
};

export function Details({ file, found, peek, onLookInside, onClose }: DetailsProps) {
  const { store, openStorage, showDialog } = useApp();
  const { texts, library, vault, transcribing } = useAppState();
  const transcripts = transcribing?.ended.findLast((one) => one.fileId === file.id)?.number ?? 0;
  const formats = useFormats();
  const actions = useFileActions();
  const [details, setDetails] = useState<FileDetails | null>(null);
  const [inside, setInside] = useState<string | null>(null);
  const facts = useSetting("general.fileDetails");
  const open = facts.value === "on";
  const Fold = open ? ChevronDown : ChevronRight;
  const warning = inside && (
    <span className="details-note">
      {`Its contents are of another type: ${inside === "exe" ? "a program" : fileTypeName(inside)}.`}
    </span>
  );
  const readable = !file.missing && !file.cloudOnly;
  useEffect(() => {
    let current = true;
    const timer = setTimeout(() => {
      // Without the answer, the pane still shows everything the list knows.
      store.core.getFile(file.id).then(
        (answer) => current && setDetails(answer),
        () => undefined,
      );
      if (!readable) return;
      store.core.getUnexpectedType(file.id).then(
        (answer) => current && setInside(answer),
        () => undefined,
      );
    }, SETTLE_MS);
    return () => {
      current = false;
      clearTimeout(timer);
    };
    // oxlint-disable-next-line react/exhaustive-effect-dependencies -- another tag shows at once
  }, [store, file.id, readable, library]);

  const pictures = useSetting("preview.pictures").value === "on";
  const byItself = useSetting("preview.text").value === "auto" || found !== undefined || !peek;
  const most = useSetting("preview.most").value;
  const [anyway, setAnyway] = useState(false);
  const tooLarge = most !== "any" && file.size > Number(most) * MB && !found && !anyway;
  const openable = details?.openable ?? true;
  const read = texts ? details?.text : null;
  const { helps, suggests } = useAssistant();
  return (
    <aside className="panel details" aria-label="Details">
      <header>
        <FileIcon large extension={file.extension} />
        <h2>{file.name}</h2>
        {details && (
          <Button
            look="icon"
            icon={Star}
            aria-label="Bookmark"
            aria-pressed={details.bookmarked}
            title={details.bookmarked ? "Remove the bookmark" : "Bookmark this file"}
            onClick={() =>
              void store.attempt(async () => {
                await store.core.setBookmark(file.id, !details.bookmarked);
                store.libraryChanged();
              })
            }
          />
        )}
        {onClose && <Button look="icon" icon={X} aria-label="Close details" onClick={onClose} />}
      </header>
      {pictures && readable && !tooLarge && (
        <div className="details-picture">
          <SmallPicture file={file} side={PICTURE} />
        </div>
      )}
      <div className="details-actions">
        <div className="buttons">
          {openable && (
            <Button look="main" disabled={file.missing || file.cloudOnly} onClick={() => void actions.open(file)}>
              Open
            </Button>
          )}
          <Button disabled={file.missing} onClick={() => void actions.reveal(file)}>
            Show in folder
          </Button>
        </div>
        {details?.archive && readable && <Button onClick={() => onLookInside(file)}>See what is inside</Button>}
        {texts && readable && !details?.archive && <Button onClick={() => showDialog({ name: "facts", file })}>Names and dates</Button>}
        {details?.tables && readable && <Button onClick={() => showDialog({ name: "tables", file })}>Show tables</Button>}
        {texts && details?.recording && readable && <TranscribeButton file={file} />}
        {helps && readable && read && !read.problem && (
          <div className="buttons">
            <Button onClick={() => showDialog({ name: "summary", file })}>Summarise</Button>
            {suggests && <Button onClick={() => showDialog({ name: "suggest", file })}>Suggest a name and tags</Button>}
          </div>
        )}
        {vault && vault.state !== "none" && !file.missing && !file.cloudOnly && (
          <Button onClick={() => showDialog({ name: "vault", step: { do: "add", file } })}>Put in the vault…</Button>
        )}
      </div>
      {!openable && <p className="small muted">Programs, scripts and unclear file types can only be shown in their folder.</p>}
      {file.missing && <p className="small muted">Its folder is not connected or can’t be read, so it can’t be opened.</p>}
      {file.cloudOnly && <p className="small muted">Stored only in the cloud. Neofile does not open it, because that would download it.</p>}
      <h3>
        <button type="button" className="details-fold" aria-expanded={open} onClick={() => facts.set(open ? "off" : "on")}>
          <Fold className="icon" aria-hidden />
          File details
        </button>
      </h3>
      {/* A file that is not what it says it is must not be missed. */}
      {!open && warning}
      <dl hidden={!open}>
        <dt>Type</dt>
        <dd>
          {fileTypeName(file.extension)}
          {warning}
        </dd>
        <dt>Size</dt>
        <dd>{formatSize(file.size)}</dd>
        <dt>Modified</dt>
        <dd>{formatDateTime(file.modifiedMs, formats)}</dd>
        {details && (
          <>
            <dt>Created</dt>
            <dd>{formatDateTime(details.createdMs, formats)}</dd>
          </>
        )}
        {details && details.copies > 0 && (
          <>
            <dt>Copies</dt>
            <dd>
              {`${formatCount(details.copies, "exact copy", "exact copies")} `}
              <Button look="link" onClick={() => openStorage("duplicates")}>
                Show copies
              </Button>
            </dd>
          </>
        )}
        {details && (
          <>
            <dt>Groups</dt>
            <dd>
              {details.groups.map((group) => (
                <span key={group.id} className="group-name">
                  {group.kind === "tag" ? <Tag className="icon" aria-label="Tag" /> : <Bookmark className="icon" aria-label="Collection" />}
                  {group.name}
                </span>
              ))}
              <Button look="link" onClick={() => showDialog({ name: "grouping", file })}>
                {details.groups.length > 0 ? "Change" : details.note ? "Add tags or collections" : "Add tags, collections or a note"}
              </Button>
            </dd>
          </>
        )}
        <dt>Folder</dt>
        <dd>
          {pathParts(file.displayFolder).map(({ text, start }) => (
            <Fragment key={start}>
              {text}
              <wbr />
            </Fragment>
          ))}
        </dd>
      </dl>
      {details?.note && (
        <section className="note-section" aria-labelledby="note">
          <header>
            <h3 id="note">Note</h3>
            <Button look="link" aria-label="Change the note" onClick={() => showDialog({ name: "grouping", file })}>
              Change
            </Button>
          </header>
          {/* A long note scrolls, so the keyboard has to reach it. Another file starts at its top. */}
          {/* oxlint-disable-next-line jsx-a11y/no-noninteractive-tabindex, jsx-a11y/prefer-tag-over-role */}
          <div key={file.id} className="reading note" role="group" aria-label="Text of the note" tabIndex={0}>
            {details.note}
          </div>
        </section>
      )}
      {read?.problem && (
        <p className="small muted">{`Its text can’t be searched: ${skipReason(read.problem)[0].toLowerCase()}.`}</p>
      )}
      {tooLarge && ((read && !read.problem) || (pictures && hasPicture(file))) && (
        <p className="small muted">
          {`Larger than ${most} MB, so there is no preview. `}
          <Button look="link" onClick={() => setAnyway(true)}>
            Show it
          </Button>
        </p>
      )}
      {read && !read.problem && !tooLarge && !byItself && !peek?.on && (
        <div className="buttons">
          <Button onClick={() => peek?.set(true)}>Show the text</Button>
        </div>
      )}
      {read && !read.problem && !tooLarge && (byItself || peek?.on) && (
        <Preview
          // A new transcript is shown at once.
          key={transcripts}
          fileId={file.id}
          fileName={file.name}
          text={found?.text ?? ""}
          passageId={found?.passageId}
          partial={read.partial}
        />
      )}
    </aside>
  );
}
