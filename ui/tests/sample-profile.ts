import type { Profile, ProfileCore } from "../src/bridge/profile";
import { SampleDocuments } from "./sample-documents";

/** The part of the made-up core that knows who uses it. */
export class SampleProfile extends SampleDocuments implements ProfileCore {
  /** Somebody who has done the first steps. Null is somebody new. */
  profile: Profile | null = { name: "Asha", birthDate: null, picture: null, finished: true };
  /** What the next file picker returns. */
  photo = new ArrayBuffer(0);

  getProfile = async () => this.profile;
  saveProfile = async (profile: Omit<Profile, "finished">) => {
    this.profile = { ...profile, name: profile.name.trim(), finished: this.profile?.finished ?? false };
    return this.profile;
  };
  finishSetup = async () => {
    this.profile = { name: "", birthDate: null, picture: null, ...this.profile, finished: true };
    return this.profile;
  };
  choosePicture = async () => this.photo;
}
