import type { Page } from "../src/bridge/types";
import type { CodeHit, CodeMap, CodeSearch, ConfigFile, DocumentsCore, GraphPoint, GraphView, ExtractPlan, ExtractReport, TableList, VersionGroup, CheckItem, CheckResult, Deadlines, Entities, Evidence, FileFacts, TimelineList } from "../src/bridge/documents";

/** The part of the made-up core that answers about single documents. */
export class SampleDocuments implements DocumentsCore {
  tables: TableList = {
    problem: null,
    complete: true,
    tables: [
      {
        number: 1,
        place: 'Sheet "Costs", A1:C3',
        rows: 3,
        columns: 3,
        start: [
          ["Region", "Quarter 1", "Quarter 2"],
          ["North", "4,12,000", "4,48,000"],
          ["South", "3,90,500", ""],
        ],
        merged: false,
        nested: false,
        uncalculated: 1,
        truncated: false,
        doubt: null,
      },
      {
        number: 2,
        place: 'Sheet "Rates", B2:C900',
        rows: 899,
        columns: 2,
        start: [
          ["Item", "Rate"],
          ["Print", "8,240"],
        ],
        merged: true,
        nested: false,
        uncalculated: 0,
        truncated: false,
        doubt: null,
      },
    ],
  };
  /** Numbers of the tables that were saved. */
  savedTables: number[] = [];
  plan: ExtractPlan = {
    id: 1,
    folder: "D:\\Out\\invoices-2024",
    files: 3,
    size: 4096,
    skipped: [{ name: "older.exe", reason: "exists" }],
    skippedCount: 1,
  };
  report: ExtractReport = { folder: "D:\\Out\\invoices-2024", files: 3, failed: [], failedCount: 0, unmarked: 0, stopped: null };
  /** What was chosen in each plan, and the plans that were approved. */
  planned: string[][] = [];
  approved: number[] = [];
  revealed = 0;
  planExtract = async (_: number, chosen: string[]) => {
    this.planned.push(chosen);
    return this.plan;
  };
  approveExtract = async (planId: number) => {
    this.approved.push(planId);
    return this.report;
  };
  cancelExtract = async () => {};
  getExtractProgress = async () => null;
  revealExtracted = async () => {
    this.revealed += 1;
  };
  entities: Entities = { items: [], total: 0, cut: false };
  evidence: Evidence[] = [];
  timeline: TimelineList = { events: [], open: [], cut: false };
  deadlines: Deadlines = { due: [], upcoming: [], cut: false };
  checks: CheckResult[] = [];
  facts: FileFacts = { dates: [], amounts: [], organisations: [], related: [] };
  /** What the person said about dates, reminders and lists. */
  said: unknown[][] = [];
  code: CodeMap = { projects: [], outlined: 0, waiting: 0, cut: false };
  configs: ConfigFile[] = [];
  codeHits: CodeHit[] = [];
  codeAsked: unknown[] = [];
  graphs: GraphView[] = [];
  middles: GraphPoint[] = [];
  knowledgeGraph = async (middle: GraphPoint) => {
    this.middles.push(middle);
    return this.graphs.find(({ nodes }) => JSON.stringify(nodes[0]?.point) === JSON.stringify(middle)) ?? { nodes: [], edges: [], cut: false };
  };
  codeMap = async () => this.code;
  codeConfigs = async () => this.configs;
  searchCode = async (text: string, what: CodeSearch, project: number | null) => {
    this.codeAsked.push([text, what, project]);
    return { items: this.codeHits.filter((hit) => (hit.what === "comment") === (what === "comments")), nextCursor: null };
  };
  knowledgeEntities = async () => this.entities;
  knowledgeEntity = async () => this.evidence;
  knowledgeTimeline = async () => this.timeline;
  knowledgeDeadlines = async () => this.deadlines;
  correctDate = async (...what: [number, string, string | null, boolean]) => {
    this.said.push(what);
  };
  setReminder = async (...what: [number, string, number | null]) => {
    this.said.push(what);
  };
  checkDocuments = async (items: CheckItem[]) => {
    this.said.push([items]);
    return this.checks;
  };
  getFileFacts = async () => this.facts;
  versions: Page<VersionGroup> = { items: [], nextCursor: null };
  apart: [number, number[], boolean][] = [];
  listVersions = async () => this.versions;
  setVersionsApart = async (fileId: number, others: number[], apart: boolean) => {
    this.apart.push([fileId, others, apart]);
  };
  listTables = async () => this.tables;
  exportTable = async (_: number, number: number) => {
    this.savedTables.push(number);
    return { guarded: number === 2 ? 1 : 0 };
  };
}
