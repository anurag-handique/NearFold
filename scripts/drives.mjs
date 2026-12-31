// Runs the organiser's tests on real small drives: a full one, and one inside a folder of another drive.
//
//   node scripts/drives.mjs
//
// Each drive is a file that is attached for the length of the tests. No other drive is touched. Attaching
// needs an administrator on Windows, and root or sudo on Linux.
import { spawnSync } from "node:child_process";
import { mkdirSync, mkdtempSync, realpathSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

const windows = process.platform === "win32";
const MEGABYTES = 64;

function run(command, args, options = {}) {
  const { status, stdout, stderr, error } = spawnSync(command, args, { encoding: "utf8", ...options });
  if (error) throw error;
  if (status !== 0) throw new Error(`${command} ${args.join(" ")}\n${stdout ?? ""}${stderr ?? ""}`);
  return stdout;
}

const asRoot = (...command) => (process.getuid() === 0 ? run(command[0], command.slice(1)) : run("sudo", command));

function diskpart(work, ...lines) {
  const script = join(work, "diskpart.txt");
  writeFileSync(script, `${lines.join("\r\n")}\r\n`);
  return run("diskpart", ["/s", script]);
}

/** Makes a drive in `image`, shows it at `drive` and also inside another folder, at `inside`. */
function attach(work, system, image, inside) {
  if (windows) {
    const letter = [..."ZYXWVUTSRQPONMLKJIHGFE"].find((one) => {
      try {
        realpathSync.native(`${one}:\\`);
        return false;
      } catch (error) {
        return error.code === "ENOENT";
      }
    });
    if (!letter) throw new Error("No free drive letter.");
    diskpart(
      work,
      `create vdisk file="${image}" maximum=${MEGABYTES} type=fixed`,
      `select vdisk file="${image}"`,
      "attach vdisk",
      "create partition primary",
      `format fs=${system} quick label=nearfold`,
      `assign letter=${letter}`,
      `assign mount="${inside}"`,
    );
    return `${letter}:\\`;
  }
  const drive = join(work, "drive");
  mkdirSync(drive);
  run("truncate", ["-s", `${MEGABYTES}M`, image]);
  // No space kept for root, so that full means full for everybody.
  run("mkfs.ext4", ["-q", "-m", "0", image]);
  asRoot("mount", "-o", "loop", image, drive);
  asRoot("chown", `${process.getuid()}:${process.getgid()}`, drive);
  // Only root may look into it, so the tests could not.
  asRoot("rmdir", join(drive, "lost+found"));
  asRoot("mount", "--bind", drive, inside);
  return drive;
}

function detach(work, image, inside) {
  const steps = windows
    ? [() => diskpart(work, `select vdisk file="${image}"`, "detach vdisk")]
    : [() => asRoot("umount", inside), () => asRoot("umount", join(work, "drive"))];
  let clean = true;
  for (const step of steps) {
    try {
      step();
    } catch (error) {
      clean = false;
      console.error(error.message);
    }
  }
  return clean;
}

let failed = false;
// FAT is what USB sticks have. It keeps files in another way and gives them no lasting identity.
for (const system of windows ? ["ntfs", "fat32"] : ["ext4"]) {
  console.log(`\n${system}`);
  // The long name, because the runner's temporary folder has a short one on Windows.
  const work = realpathSync.native(mkdtempSync(join(tmpdir(), "nearfold-drives-")));
  const image = join(work, windows ? "drive.vhd" : "drive.img");
  const inside = join(work, "files", "Documents");
  mkdirSync(inside, { recursive: true });
  try {
    const drive = attach(work, system, image, inside);
    const env = { ...process.env, NEARFOLD_DRIVE: drive, NEARFOLD_TWO_DRIVES: join(work, "files") };
    // One at a time, because they share the drive.
    const tests = ["test", "--locked", "-p", "nearfold-core", "--lib", "--test", "drives", "drive_", "--"];
    const { status } = spawnSync("cargo", [...tests, "--ignored", "--nocapture", "--test-threads=1"], { env, stdio: "inherit" });
    failed ||= status !== 0;
  } catch (error) {
    failed = true;
    console.error(error.message);
  }
  // A folder that still shows the drive must not be emptied.
  if (detach(work, image, inside)) rmSync(work, { recursive: true, force: true });
  else failed = true;
}
process.exit(failed ? 1 : 0);
