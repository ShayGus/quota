/**
 * Tailscale as one journey sees it: a stand-in for its program, which answers
 * with the status written here (`src-tauri/examples/tailscale_stand_in.rs`).
 * The real one is never run, so no journey reads the runner's Tailscale
 * network.
 */
import {
  copyFileSync,
  existsSync,
  mkdirSync,
  readFileSync,
  writeFileSync,
} from "node:fs";
import { join } from "node:path";
import process from "node:process";

const EXE = process.platform === "win32" ? ".exe" : "";
const PROGRAM =
  process.env["QUOTA_E2E_TAILSCALE_STAND_IN"] ??
  join("src-tauri", "target", "e2e", `tailscale-stand-in${EXE}`);

/**
 * What this computer is called on the stand-in's network. The number is one
 * every Linux and Windows computer has to itself, so the page can answer there.
 */
export const COMPUTER = { name: "my-computer.example.ts.net", number: "127.77.0.1" };

export class StandIn {
  private readonly folder: string;
  private readonly program: string;

  public constructor(root: string) {
    this.folder = join(root, "tailscale");
    this.program = join(this.folder, `tailscale${EXE}`);
    mkdirSync(this.folder, { recursive: true });
  }

  /** What the launcher needs to use this in Tailscale's place. */
  public get environment(): NodeJS.ProcessEnv {
    return { QUOTA_E2E_TAILSCALE: this.program };
  }

  /** Installs the program and signs this computer in. */
  public connect(): void {
    copyFileSync(PROGRAM, this.program);
    writeFileSync(
      join(this.folder, "status.json"),
      JSON.stringify({
        BackendState: "Running",
        TailscaleIPs: [COMPUTER.number, "fd7a:115c:a1e0::1"],
        Self: { DNSName: `${COMPUTER.name}.` },
        CurrentTailnet: { MagicDNSEnabled: true },
      }),
    );
  }

  /** Every call the application made of the program. */
  public calls(): string[] {
    const file = join(this.folder, "calls.txt");
    return existsSync(file) ? readFileSync(file, "utf8").trim().split("\n") : [];
  }
}
