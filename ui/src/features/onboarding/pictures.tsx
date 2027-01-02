import { ArrowRight, Check, Lock, MessageSquareText, Search } from "lucide-react";
import type { ReactNode } from "react";
import { PRODUCT_NAME } from "../../shared/product";
import { MOVE, OUT, type Motion } from "./motion";

/** A feature in the tour: its words, and a small moving picture of it. The files in the pictures are examples. */
export type Scene = {
  name: string;
  headline: [string, string];
  detail: string;
  /** How long it is shown, in milliseconds at normal speed. */
  length: number;
  picture: ReactNode;
  play(motion: Motion): void;
};

/** What this build and this PC can do. The tour shows nothing else. */
export type Abilities = { ai: boolean; voice: boolean; texts: boolean; vault: boolean; organise: boolean };

const KINDS = { PDF: "#c43e35", DOC: "#2b64b8", XLS: "#23784a", JPG: "#7a52a8", MP4: "#5b5fc7" };
type Kind = keyof typeof KINDS;

function FileIcon({ kind, className = "" }: { kind: Kind; className?: string }) {
  return (
    <svg className={`pic-file ${className}`} viewBox="0 0 32 40">
      <path d="M3 1.5h18l8 8v29H3z" fill="#fff" stroke="#b4bcc5" />
      <path d="M21 1.5v8h8" fill="#eef1f4" stroke="#b4bcc5" />
      <rect y="20" width="25" height="12" rx="1.5" fill={KINDS[kind]} />
      <text x="12.5" y="29" textAnchor="middle" fontSize="8.5" fontWeight="700" fill="#fff">
        {kind}
      </text>
    </svg>
  );
}

export function FolderIcon({ small }: { small?: boolean }) {
  return (
    <svg className={small ? "pic-folder pic-folder-small" : "pic-folder"} viewBox="0 0 48 40" aria-hidden="true">
      <path d="M3 6a2 2 0 012-2h13l5 5h20a2 2 0 012 2v8H3z" fill="#d9a032" />
      <path d="M3 14h42v20a2 2 0 01-2 2H5a2 2 0 01-2-2z" fill="#f7cd62" />
    </svg>
  );
}

type RowProps = { kind?: Kind; icon?: ReactNode; name: string; where: string; children?: ReactNode };

function Row({ kind, icon, name, where, children }: RowProps) {
  return (
    <div className="pic-row">
      {icon ?? (kind && <FileIcon kind={kind} />)}
      <div className="pic-name">
        <b>{name}</b>
        <span>{where}</span>
      </div>
      {children}
    </div>
  );
}

const everything = (ai: boolean): Scene => ({
  name: "All",
  headline: ai ? ["Your files, with AI", "that stays private."] : ["Your files and folders.", "All in one place."],
  detail: ai
    ? "Search, ask questions, summarise and organise, all in one place. The AI runs on your PC, and your files are never uploaded."
    : "Search them, read them and keep them in order, privately on your PC.",
  length: 6200,
  picture: (
    <>
      <div className="pic-tops">
        {["Documents", "Downloads", "Pictures", "Work"].map((name) => (
          <div key={name}>
            <FolderIcon />
            <span>{name}</span>
          </div>
        ))}
      </div>
      <div className="pic-rows">
        <Row kind="PDF" name="Lease-agreement.pdf" where="Documents">
          <em>Today</em>
        </Row>
        <Row kind="XLS" name="Home-budget.xlsx" where="Downloads">
          <em>Yesterday</em>
        </Row>
        <Row kind="DOC" name="Project-plan.docx" where="Work">
          <em>22 December</em>
        </Row>
      </div>
      <div className="pic-ask-bar">
        {ai ? <MessageSquareText className="pic-icon" /> : <Search className="pic-icon" />}
        <span className="pic-typed">{ai ? "Summarise my lease agreement" : "lease agreement"}</span>
        <i>{ai ? "Ask" : "Search"}</i>
      </div>
    </>
  ),
  play(motion) {
    motion.all(".pic-tops > div").forEach((each, index) => motion.rise(each, 100 + index * 80));
    motion.all(".pic-row").forEach((row, index) => {
      const at = 900 + index * 420;
      const from = `translate(${36 + index * 134}px, ${-92 - index * 60}px)`;
      motion.move(
        row.querySelector(".pic-file") ?? undefined,
        [{ opacity: 0, transform: from }, { opacity: 1, offset: 0.25 }, { opacity: 1, transform: "none" }],
        at,
        820,
        MOVE,
      );
      for (const words of row.querySelectorAll(".pic-name, em")) motion.slide(words, at + 520, 420, 12);
    });
    motion.rise(".pic-ask-bar", 2500);
    motion.write(".pic-ask-bar .pic-typed", 3050, 1300, 28);
    motion.press(".pic-ask-bar i", 4600);
  },
});

const ask = (voice: boolean): Scene => ({
  name: "Ask",
  headline: ["Ask your documents.", "See the sources."],
  detail: `${voice ? "Type or talk. " : ""}${PRODUCT_NAME} answers in plain language from your own documents, and shows where each answer comes from.`,
  length: 5600,
  picture: (
    <div className="pic-pad">
      <p className="pic-question">When does my lease end?</p>
      <p className="pic-answer">
        <span>
          Your lease ends on <b>31 January</b>.
        </span>
        <span>You need to give three months’ notice.</span>
      </p>
      <small>Sources</small>
      <div className="pic-sources">
        <Row kind="PDF" name="Lease-agreement.pdf" where="Page 3" />
        <Row kind="DOC" name="Landlord-letter.docx" where="Section 2" />
      </div>
    </div>
  ),
  play(motion) {
    motion.rise(".pic-question", 200);
    motion.all(".pic-answer span").forEach((line, index) => motion.write(line, 1000 + index * 750, 750));
    motion.rise("small", 2650);
    motion.all(".pic-row").forEach((row, index) => motion.rise(row, 2750 + index * 120));
  },
});

const POINTS = [
  ["The lease runs until 31 January.", 3],
  ["Rent is due on the first day of each month.", 5],
  ["Ending it needs three months’ notice in writing.", 11],
  ["The deposit is returned within 30 days.", 14],
] as const;

const summarise: Scene = {
  name: "Summarise",
  headline: ["Long documents.", "Clear summaries."],
  detail: "Get the key points of a file or a whole folder, each with the page it came from.",
  length: 6000,
  picture: (
    <div className="pic-pad pic-summary">
      <Row kind="PDF" name="Lease-agreement.pdf" where="24 pages">
        <em>Summary</em>
      </Row>
      <div className="pic-meter">
        <i />
      </div>
      <ul>
        {POINTS.map(([point, page]) => (
          <li key={page}>
            <span>{point}</span>
            <em>Page {page}</em>
          </li>
        ))}
      </ul>
    </div>
  ),
  play(motion) {
    motion.rise(".pic-row", 80);
    motion.rise(".pic-meter", 200);
    motion.grow(".pic-meter i", 450, 1300, 0, 1, "cubic-bezier(.3,0,.3,1)");
    motion.fade(".pic-meter", 1850, 260, 1, 0);
    motion.rise(".pic-row > em", 1950);
    motion.all("li").forEach((point, index) => {
      motion.rise(point, 2000 + index * 420, 480, 10);
      motion.slide(point.querySelector("em") ?? undefined, 2260 + index * 420, 360, 10);
    });
  },
};

const MOVES = [
  ["PDF", "scan_0412.pdf", "Bills", "Electricity-bill.pdf"],
  ["DOC", "document (3).docx", "Work", "Project-proposal.docx"],
  ["XLS", "Untitled.xlsx", "Home", "Home-budget.xlsx"],
] as const;

const organise: Scene = {
  name: "Organise",
  headline: ["Describe the order.", "Approve the plan."],
  detail: "Say how you want your files arranged. AI suggests names and folders, and nothing changes until you approve.",
  length: 6400,
  picture: (
    <div className="pic-pad pic-organise">
      <p className="pic-question">Sort my downloads into folders</p>
      {MOVES.map(([kind, before, folder, after]) => (
        <div key={before} className="pic-row">
          <FileIcon kind={kind} />
          <div className="pic-name">{before}</div>
          <ArrowRight className="pic-icon" />
          <div className="pic-to">
            <FolderIcon small />
            <div className="pic-name">
              <b>{after}</b>
              <span>{folder}</span>
            </div>
          </div>
        </div>
      ))}
      <div className="pic-approve">
        <span className="pic-before">3 changes to approve</span>
        <span className="pic-good">
          <Check className="pic-icon" />3 files sorted. You can undo this.
        </span>
        <i>Approve</i>
      </div>
    </div>
  ),
  play(motion) {
    motion.rise(".pic-question", 150);
    motion.all(".pic-row").forEach((row, index) => {
      motion.rise(row, 800 + index * 110);
      motion.slide(row.querySelector(".pic-icon") ?? undefined, 1700 + index * 380, 360, -10);
      motion.slide(row.querySelector(".pic-to") ?? undefined, 1820 + index * 380, 460, -18);
    });
    motion.rise(".pic-approve", 3150);
    motion.fade(".pic-before", 4500, 160, 1, 0);
    motion.press(".pic-approve i", 4300);
    motion.fade(".pic-approve i", 4560, 200, 1, 0);
    motion.rise(".pic-good", 4700, 420, 8);
  },
};

const LINES = [90, 64, 0, 100, 93, 76, 88, 52];

const search: Scene = {
  name: "Search",
  headline: ["Find it by what", "it says."],
  detail: `Remember a few words from a receipt or a contract? ${PRODUCT_NAME} takes you to the right page.`,
  length: 5600,
  picture: (
    <>
      <div className="pic-search">
        <Search className="pic-icon" />
        <span className="pic-typed">washing machine warranty</span>
      </div>
      <div className="pic-found">
        <div className="pic-picked" />
        <Row kind="PDF" name="Appliance-receipt.pdf" where="Page 2" />
        <Row kind="DOC" name="Kitchen-notes.docx" where="Section 4" />
        <Row kind="XLS" name="Home-expenses.xlsx" where="Sheet: Repairs" />
      </div>
      <div className="pic-page">
        <small>Page 2</small>
        {LINES.map((width) =>
          width ? (
            <u key={width} style={{ width: `${width}%` }} />
          ) : (
            <p key="found">
              <s />
              Washing machine
              <br />
              warranty: 5 years
            </p>
          ),
        )}
      </div>
    </>
  ),
  play(motion) {
    motion.rise(".pic-search", 80, 420, -10);
    motion.write(".pic-typed", 430, 1200, 24);
    motion.all(".pic-row").forEach((row, index) => motion.rise(row, 1730 + index * 80));
    motion.fade(".pic-picked", 2380, 220, 0, 1);
    motion.slide(".pic-page", 2450, 560, 32);
    motion.grow(".pic-page s", 2980, 520);
  },
};

const STOPS = [
  ["Downloads", "3 November"],
  ["Desktop", "9 November"],
  ["Travel", "18 November"],
] as const;

const trace: Scene = {
  name: "Trace",
  headline: ["Lost a file?", "Follow its trail."],
  detail: "See where it was first saved, when it moved, and where it is now.",
  length: 5600,
  picture: (
    <div className="pic-pad pic-trace">
      <b className="pic-title">Visa-application.pdf</b>
      <div className="pic-trail">
        <div className="pic-line">
          <i />
        </div>
        {STOPS.map(([folder, day]) => (
          <div key={folder} className="pic-stop">
            <FolderIcon />
            <b>{folder}</b>
            <span>{day}</span>
          </div>
        ))}
        <FileIcon kind="PDF" className="pic-moving" />
      </div>
      <p className="pic-good">
        <Check className="pic-icon" />
        It is in Documents › Travel
      </p>
    </div>
  ),
  play(motion) {
    motion.rise(".pic-title", 60);
    motion.all(".pic-stop").forEach((stop, index) => motion.rise(stop, 200 + index * 90));
    const step = ((motion.all(".pic-trail")[0]?.offsetWidth ?? 0) - 168) / 2;
    // At rest the file is at the last stop, so that the picture is right without movement too.
    const at = (stop: number) => ({ transform: `translateX(${(stop - 2) * step}px)` });
    motion.move(".pic-moving", [{ ...at(0), opacity: 0 }, { ...at(0), opacity: 1 }], 700, 420);
    motion.move(".pic-moving", [at(0), at(1)], 1400, 900, MOVE, "forwards");
    motion.move(".pic-moving", [at(1), at(2)], 2700, 900, MOVE, "forwards");
    motion.grow(".pic-line i", 1400, 900, 0, 0.5);
    motion.grow(".pic-line i", 2700, 900, 0.5, 1, MOVE, "forwards");
    motion.rise(".pic-good", 3650);
  },
};

const DATES = [
  ["JAN", 4, "Electricity bill", "Payment due", "In 3 days"],
  ["JAN", 31, "Lease agreement", "Lease ends", "In 30 days"],
  ["FEB", 12, "Car insurance", "Renews", "In 42 days"],
] as const;

const dates: Scene = {
  name: "Dates",
  headline: ["Know what is", "coming up."],
  detail: "Bills, leases and renewals, gathered from your documents into one list.",
  length: 4800,
  picture: (
    <div className="pic-pad pic-dates">
      <b className="pic-title">Coming up</b>
      {DATES.map(([month, day, name, what, when]) => (
        <Row
          key={name}
          name={name}
          where={what}
          icon={
            <div className="pic-day">
              <span>{month}</span>
              <b>{day}</b>
            </div>
          }
        >
          <em>{when}</em>
        </Row>
      ))}
    </div>
  ),
  play(motion) {
    motion.rise(".pic-title", 60);
    motion.all(".pic-row").forEach((row, index) => motion.rise(row, 250 + index * 260, 560));
  },
};

const box = (
  <span className="pic-box">
    <Check />
  </span>
);

const space: Scene = {
  name: "Space",
  headline: ["Make room", "on your PC."],
  detail: "Find identical copies and large files. Nothing is removed unless you say so.",
  length: 6000,
  picture: (
    <div className="pic-pad">
      <b className="pic-title">3 identical copies</b>
      <Row kind="MP4" name="Holiday-video.mp4" where="Pictures">
        <em>Keep</em>
      </Row>
      <div className="pic-copies">
        <Row kind="MP4" name="Holiday-video.mp4" where="Downloads">
          {box}
        </Row>
        <Row kind="MP4" name="Holiday-video.mp4" where="Desktop">
          {box}
        </Row>
      </div>
      <div className="pic-disk">
        <i />
        <i className="pic-extra" />
      </div>
      <p className="pic-disk-words">
        <span>This PC</span>
        <b className="pic-before">4.8 GB in extra copies</b>
        <b className="pic-after">4.8 GB reclaimed</b>
      </p>
    </div>
  ),
  play(motion) {
    motion.rise(".pic-title", 60);
    motion.all(".pic-row").forEach((row, index) => motion.rise(row, 180 + index * 100));
    motion.rise(".pic-disk", 500);
    motion.rise(".pic-disk-words", 500);
    motion.all(".pic-box svg").forEach((tick, index) =>
      motion.move(tick, [{ opacity: 0, transform: "scale(.6)" }, { opacity: 1, transform: "none" }], 1700 + index * 380, 220),
    );
    motion.all(".pic-copies .pic-row").forEach((row, index) =>
      motion.move(row, [{ opacity: 1, transform: "none" }, { opacity: 0, transform: "translateX(28px)" }], 3000 + index * 100, 320, OUT, "forwards"),
    );
    motion.grow(".pic-extra", 3350, 900, 1, 0.3);
    motion.fade(".pic-before", 3350, 200, 1, 0);
    motion.fade(".pic-after", 3600, 300, 0, 1);
  },
};

const PRIVATE = [
  ["JPG", "Passport-scan.jpg", "Documents"],
  ["PDF", "Employment-contract.pdf", "Work"],
  ["PDF", "Tax-return.pdf", "Documents"],
] as const;

const vault: Scene = {
  name: "Vault",
  headline: ["Keep private files", "private."],
  detail: "Store encrypted copies of passports and contracts in a vault with its own password.",
  length: 5000,
  picture: (
    <div className="pic-pad pic-vault">
      <b className="pic-title">Vault</b>
      {PRIVATE.map(([kind, name, folder]) => (
        <Row key={name} kind={kind} name={name} where={`Added from ${folder}`}>
          <em className="pic-good">
            <Lock className="pic-icon" />
            Encrypted
          </em>
        </Row>
      ))}
      <p className="pic-key">Opens only with your password or recovery key</p>
    </div>
  ),
  play(motion) {
    motion.rise(".pic-title", 60);
    motion.all(".pic-row").forEach((row, index) => {
      motion.rise(row, 200 + index * 110);
      motion.slide(row.querySelector("em") ?? undefined, 1300 + index * 480, 380, 10);
    });
    motion.rise(".pic-key", 2900);
  },
};

export function tourScenes(can: Abilities): Scene[] {
  const ai = can.ai && can.texts;
  return [
    everything(ai),
    ...(ai ? [ask(can.voice), summarise] : []),
    ...(ai && can.organise ? [organise] : []),
    ...(can.texts ? [search] : []),
    trace,
    ...(can.texts ? [dates] : []),
    space,
    ...(can.vault ? [vault] : []),
  ];
}
