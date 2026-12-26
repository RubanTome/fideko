import { defineConfig, devices } from "@playwright/test";
import { mkdtempSync } from "node:fs";
import { tmpdir } from "node:os";
import { resolve, join } from "node:path";
import { randomBytes } from "node:crypto";

// A whole disposable installation: no developer databases, profiles, or .env.
const installation = mkdtempSync(join(tmpdir(), "fideko-accounts-e2e-"));
const baseURL = "http://127.0.0.1:18389";
export default defineConfig({
  testDir: "./e2e/accounts",
  workers: 1,
  timeout: 120000,
  reporter: "list",
  outputDir: "test-results/accounts",
  use: {
    actionTimeout: 10000,
    ...devices["Desktop Chrome"],
    channel: "chrome",
    baseURL,
    locale: "en-US",
    trace: "retain-on-failure",
  },
  webServer: {
    command: resolve(process.env.CARGO_TARGET_DIR || "target", "debug/wealthfolio-server"),
    cwd: installation,
    url: baseURL,
    reuseExistingServer: false,
    timeout: 60000,
    env: {
      WF_LISTEN_ADDR: "127.0.0.1:18389",
      WF_DB_PATH: join(installation, "app.db"),
      WF_DATA_DIR: installation,
      WF_STATIC_DIR: process.env.WF_PROFILE_STATIC_DIR || resolve("dist"),
      WF_SECRET_KEY: randomBytes(32).toString("base64"),
      WF_DB_REQUIRE_ENCRYPTION: "false",
      // A throwaway server password: setting one turns user accounts on.
      WF_AUTH_PASSWORD_HASH:
        "$argon2id$v=19$m=4096,t=1,p=4$ZSisG5cJkN75XIpI14P5Mw$CY2K5cCjHcSmr2b5PjlIyQtNL+7ZvP38DSeoAROtRHM",
      WF_CORS_ALLOW_ORIGINS: baseURL,
      WF_MCP_ENABLED: "false",
      RUST_LOG: "warn",
    },
  },
});
