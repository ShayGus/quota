// Runs the real-app suite, on Linux on a display of its own inside made-up
// networks. The display is started in there because some systems offer theirs
// only on the network it was started in.
//
// The phone page answers on every network, and its journeys must not open it on
// the networks of whoever runs them. Where none can be made up, those journeys
// are skipped, unless QUOTA_TEST_NETWORKS says that this computer is disposable.
import { spawnSync } from "node:child_process";
import { join } from "node:path";

const NETWORKS = join("tools", "made-up-networks.sh");
const SUITE = [
  ...(process.platform === "linux" ? ["xvfb-run", "-a"] : []),
  "bunx",
  "vitest",
  "run",
  "--config",
  "vitest.e2e.config.ts",
  ...process.argv.slice(2),
];

const canMakeUp =
  process.platform === "linux" &&
  spawnSync("sh", [NETWORKS, "true"], { stdio: "inherit" }).status === 0;
if (!canMakeUp && process.env.QUOTA_TEST_NETWORKS !== "disposable") {
  if (process.env.CI !== undefined) {
    console.error("No made-up networks here, so the phone journeys cannot run.");
    process.exit(1);
  }
  console.warn("No made-up networks here: the phone journeys are skipped.");
}
const [command, ...args] = canMakeUp ? ["sh", NETWORKS, ...SUITE] : SUITE;
const result = spawnSync(command, args, { stdio: "inherit" });
if (result.error) console.error(result.error.message);
process.exit(result.status ?? 1);
