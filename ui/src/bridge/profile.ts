export type Picture =
  | { kind: "icon"; name: string }
  /** A small JPEG in base64. */
  | { kind: "photo"; jpeg: string };
export type Profile = {
  name: string;
  /** As `2001-02-28`. */
  birthDate: string | null;
  picture: Picture | null;
  /** The first steps are done: the person has been asked for a password, whatever they chose. */
  finished: boolean;
};
export type Who = Pick<Profile, "name" | "picture">;

/** Who uses Nearfold. Kept on this PC only. Part of `Core`. */
export type ProfileCore = {
  getProfile(): Promise<Profile | null>;
  saveProfile(profile: Omit<Profile, "finished">): Promise<Profile>;
  finishSetup(): Promise<Profile>;
  /** Rust opens the file picker. The picture as it is in the file, empty when cancelled. */
  choosePicture(): Promise<ArrayBuffer>;
};
