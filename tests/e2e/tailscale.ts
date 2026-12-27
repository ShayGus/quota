/**
 * Tailscale as one journey sees it: the stand-in for its program, the list
 * Serve keeps, and the door Serve opens onto this computer.
 *
 * The program is `src-tauri/tests/stand_in/tailscale.rs`, which documents the
 * folder. The real one is never run, so no journey can reach the network of the
 * person running it.
 */
import {
  copyFileSync,
  existsSync,
  mkdirSync,
  readFileSync,
  writeFileSync,
} from "node:fs";
import { createServer, request, type Server } from "node:http";
import type { AddressInfo } from "node:net";
import { join } from "node:path";
import process from "node:process";

const EXE = process.platform === "win32" ? ".exe" : "";
const PROGRAM =
  process.env["QUOTA_E2E_TAILSCALE_STAND_IN"] ??
  join("src-tauri", "target", "e2e", `tailscale-stand-in${EXE}`);

/** What this computer is called on the stand-in's network. */
export const COMPUTER = "my-computer.example.ts.net";

/** Serve's list, as `tailscale serve status --json` prints it. */
export interface ServeList {
  readonly TCP?: Readonly<Record<string, unknown>>;
  readonly Web?: Readonly<
    Record<
      string,
      { readonly Handlers: Readonly<Record<string, { readonly Proxy?: string }>> }
    >
  >;
  readonly AllowFunnel?: Readonly<Record<string, boolean>>;
}

/** One entry as somebody else's program would have set it. */
export function entry(port: number, target: string): ServeList {
  const address = `${COMPUTER}:${String(port)}`;
  return {
    TCP: { [String(port)]: { HTTPS: true } },
    Web: { [address]: { Handlers: { "/": { Proxy: target } } } },
  };
}

export class StandIn {
  /** Who opens the address. Serve names them to the page it carries. */
  public visitor = "you@example.com";
  private readonly folder: string;
  private readonly program: string;
  private readonly server: Server;

  private constructor(root: string, server: Server) {
    this.folder = join(root, "tailscale");
    this.program = join(this.folder, `tailscale${EXE}`);
    this.server = server;
    mkdirSync(this.folder, { recursive: true });
    this.connect();
  }

  /** Opens the door. The program itself is put in place by `install`. */
  public static async create(root: string): Promise<StandIn> {
    const server = createServer();
    await new Promise<void>((resolve) => {
      server.listen(0, "127.0.0.1", resolve);
    });
    const made = new StandIn(root, server);
    server.on("request", (asked, answer) => {
      const target = made.targetOf(asked.headers.host ?? "");
      if (target === null) {
        answer.writeHead(502).end();
        return;
      }
      const carried = request(
        new URL(asked.url ?? "/", target),
        {
          method: asked.method,
          setHost: false,
          headers: { ...asked.headers, "tailscale-user-login": made.visitor },
        },
        (reply) => {
          answer.writeHead(reply.statusCode ?? 502, reply.headers);
          reply.pipe(answer);
        },
      );
      carried.on("error", () => answer.writeHead(502).end());
      asked.pipe(carried);
    });
    return made;
  }

  /** What the launcher needs to use this in Tailscale's place. */
  public get environment(): NodeJS.ProcessEnv {
    return {
      QUOTA_E2E_TAILSCALE: this.program,
      QUOTA_E2E_TAILSCALE_STATE: this.folder,
      QUOTA_E2E_TAILSCALE_DOOR: `http://127.0.0.1:${String(this.port)}`,
    };
  }

  /** The port that stands for every address of this computer. */
  public get port(): number {
    return (this.server.address() as AddressInfo).port;
  }

  public install(): void {
    copyFileSync(PROGRAM, this.program);
  }

  /** Signs this computer in, with or without HTTPS turned on for its network. */
  public connect({ https = true }: { readonly https?: boolean } = {}): void {
    this.write("status.json", {
      BackendState: "Running",
      Self: { DNSName: `${COMPUTER}.` },
      TailscaleIPs: [],
      CertDomains: https ? [COMPUTER] : null,
    });
  }

  public disconnect(): void {
    this.write("status.json", { BackendState: "Stopped", Self: { DNSName: "" } });
  }

  public get serve(): ServeList {
    const file = join(this.folder, "serve.json");
    return existsSync(file) ? (JSON.parse(readFileSync(file, "utf8")) as ServeList) : {};
  }

  public set serve(list: ServeList) {
    this.write("serve.json", list);
  }

  /** Every call the application made of the program. */
  public calls(): string[] {
    const file = join(this.folder, "calls.txt");
    return existsSync(file) ? readFileSync(file, "utf8").trim().split("\n") : [];
  }

  public async close(): Promise<void> {
    this.server.closeAllConnections();
    await new Promise((resolve) => this.server.close(resolve));
  }

  private targetOf(host: string): string | null {
    const address = host.includes(":") ? host : `${host}:443`;
    return this.serve.Web?.[address]?.Handlers["/"]?.Proxy ?? null;
  }

  private write(name: string, value: unknown): void {
    writeFileSync(join(this.folder, name), JSON.stringify(value));
  }
}
