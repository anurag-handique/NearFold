import type { AddReport, SecretKind, VaultCore, VaultView } from "../src/bridge/vault";
import { SampleDocuments } from "./sample-documents";

export const VAULT_PASSWORD = "correct horse battery";
export const RECOVERY_KEY = "7QK2-M9XA-4TRW-0HZP-C3VD-8NGE-Y6BS-1JFQ";

/** The part of the made-up core that keeps a vault. Nothing is encrypted. */
export class SampleVault extends SampleDocuments implements VaultCore {
  vault: VaultView = {
    state: "none",
    folder: null,
    confirmed: false,
    older: false,
    items: [],
    work: null,
    idleMinutes: 10,
    appLock: false,
  };
  appLocked = false;
  vaultPassword = VAULT_PASSWORD;
  vaultText: string | null = "Rent 18,500 a month.";
  /** Originals that were deleted, by file. */
  removedOriginals: number[] = [];
  addFails: string | null = null;
  synced = false;
  #hidden: VaultView["items"] = [];

  #check(kind: SecretKind, secret: string) {
    if (secret !== (kind === "password" ? this.vaultPassword : RECOVERY_KEY)) {
      // oxlint-disable-next-line no-throw-literal -- commands fail with a plain object
      throw { code: "NOT_ALLOWED", message: "That does not open it. Check for typing mistakes." };
    }
  }
  getLock = async () => ({ locked: this.appLocked, on: this.vault.appLock });
  unlockApp = async (kind: SecretKind, secret: string) => {
    this.#check(kind, secret);
    this.appLocked = false;
  };
  lockApp = async () => {
    this.appLocked = this.vault.appLock;
    await this.lockVault();
  };
  setAppLock = async (on: boolean) => {
    this.vault = { ...this.vault, appLock: on };
  };
  stillHere = async () => {};
  getVault = async () => this.vault;
  createVault = async (password: string) => {
    this.vaultPassword = password;
    this.vault = { ...this.vault, state: "open", folder: "D:\\Safe\\Nearfold vault", confirmed: false };
    return RECOVERY_KEY;
  };
  chooseVault = async () => {
    this.vault = { ...this.vault, state: "locked", folder: "D:\\Safe\\Nearfold vault" };
    return true;
  };
  forgetVault = async () => {
    this.vault = { ...this.vault, state: "none", folder: null };
  };
  confirmRecovery = async (key: string) => {
    this.#check("recovery", key);
    this.vault = { ...this.vault, confirmed: true };
  };
  unlockVault = async (kind: SecretKind, secret: string) => {
    this.#check(kind, secret);
    this.vault = { ...this.vault, state: "open", confirmed: true, items: this.#hidden };
  };
  lockVault = async () => {
    if (this.vault.state !== "open") return;
    this.#hidden = this.vault.items;
    this.vault = { ...this.vault, state: "locked", items: [] };
  };
  setVaultIdle = async (minutes: number) => {
    this.vault = { ...this.vault, idleMinutes: minutes };
  };
  changeVaultPassword = async (kind: SecretKind, secret: string, password: string) => {
    this.#check(kind, secret);
    this.vaultPassword = password;
  };
  newRecoveryKey = async (password: string) => {
    this.#check("password", password);
    this.vault = { ...this.vault, confirmed: false };
    return RECOVERY_KEY;
  };
  addToVault = async (fileIds: number[]): Promise<AddReport> => {
    if (this.addFails) return { added: [], failed: [{ name: "", reason: this.addFails }], cancelled: false };
    const added = fileIds.map((fileId) => ({ fileId, itemId: `item-${fileId}`, name: `File ${fileId}`, path: `D:\\Documents\\File ${fileId}`, synced: this.synced }));
    this.vault = {
      ...this.vault,
      items: [...this.vault.items, ...added.map(({ itemId, name, path }) => ({ id: itemId, name, from: path, size: 4096, addedMs: 0, there: true }))],
    };
    return { added, failed: [], cancelled: false };
  };
  cancelVaultWork = async () => {};
  removeOriginal = async (_: string, fileId: number) => {
    this.removedOriginals.push(fileId);
  };
  readVaultText = async () => ({ text: this.vaultText, cut: false });
  saveVaultCopy = async (): Promise<string | null> => "E:\\Out\\lease.pdf";
  removeFromVault = async (itemId: string) => {
    this.vault = { ...this.vault, items: this.vault.items.filter((item) => item.id !== itemId) };
  };
}
