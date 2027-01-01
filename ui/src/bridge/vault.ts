import type { Who } from "./profile";

export type VaultItem = {
  id: string;
  name: string;
  /** Where the file was, as text to show. */
  from: string;
  size: number;
  addedMs: number;
  /** False when its encrypted file is missing, as in a half-copied vault. */
  there: boolean;
};
export type VaultView = {
  state: "none" | "missing" | "locked" | "open";
  folder: string | null;
  /** The person has shown that they wrote the recovery key down. Nothing goes in before that. */
  confirmed: boolean;
  /** The newest list of files could not be read, so some may be missing here. */
  older: boolean;
  /** Empty while it is locked. */
  items: VaultItem[];
  work: { name: string; number: number; count: number; done: number; total: number } | null;
  /** 0 is never. */
  idleMinutes: number;
  appLock: boolean;
  /** The lock of the window still opens with this vault's password, as in earlier versions. */
  sharesPassword: boolean;
  appHello: boolean;
};
export type SecretKind = "password" | "recovery";
export type AddReport = {
  added: { fileId: number; itemId: string; name: string; path: string; synced: boolean }[];
  failed: { name: string; reason: string }[];
  cancelled: boolean;
};

/** "notSetUp" means that Windows could do it, but the person has not set it up there. */
export type Hello = "ready" | "notSetUp" | "none";

/** The encrypted vault and the lock of the window. While Nearfold is locked, only the first three work. Part of `Core`. */
export type VaultCore = {
  /** `who` is there only while it is locked. */
  getLock(): Promise<{ locked: boolean; on: boolean; hello: boolean; sharesPassword: boolean; who: Who | null }>;
  unlockApp(kind: SecretKind, secret: string): Promise<void>;
  /** Windows asks for a face, a fingerprint or its PIN, and answers yes or no. */
  unlockWithHello(): Promise<void>;
  /** Locks the vault too. */
  lockApp(): Promise<void>;
  /** Turns the lock on or changes its password, which needs what opens it now. Returns a new recovery key, to show once. */
  setAppPassword(old: { kind: SecretKind; secret: string } | null, password: string): Promise<string>;
  removeAppPassword(kind: SecretKind, secret: string): Promise<void>;
  getHello(): Promise<Hello>;
  /** Windows checks the person before it is switched on. */
  setHello(on: boolean): Promise<void>;
  /** Someone is using the window, so it does not lock by itself yet. */
  stillHere(): Promise<void>;
  getVault(): Promise<VaultView>;
  /** Rust opens the folder picker. Returns the recovery key, or null when cancelled. */
  createVault(password: string): Promise<string | null>;
  /** Rust opens the folder picker. */
  chooseVault(): Promise<boolean>;
  /** Forgets where the vault is. Changes nothing in it. */
  forgetVault(): Promise<void>;
  confirmRecovery(key: string): Promise<void>;
  unlockVault(kind: SecretKind, secret: string): Promise<void>;
  lockVault(): Promise<void>;
  setVaultIdle(minutes: number): Promise<void>;
  changeVaultPassword(kind: SecretKind, secret: string, password: string): Promise<void>;
  newRecoveryKey(password: string): Promise<string>;
  /** Encrypts copies and checks them. The originals stay. */
  addToVault(fileIds: number[]): Promise<AddReport>;
  cancelVaultWork(): Promise<void>;
  /** Deletes the original after the copy was read once more. */
  removeOriginal(itemId: string, fileId: number): Promise<void>;
  /** `text` is null when it is no plain text. */
  readVaultText(itemId: string): Promise<{ text: string | null; cut: boolean }>;
  /** Rust opens the folder picker. The copy is not encrypted. Returns where it is, or null when cancelled. */
  saveVaultCopy(itemId: string): Promise<string | null>;
  removeFromVault(itemId: string): Promise<void>;
};
