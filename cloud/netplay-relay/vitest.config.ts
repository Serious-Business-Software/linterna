import { cloudflareTest } from "@cloudflare/vitest-plugin";
import { defineConfig } from "vitest/config";

export default defineConfig({
  plugins: [
    cloudflareTest({
      wrangler: { configPath: "./wrangler.jsonc" },
      // Tests never reach real Cloudflare resources.
      remoteBindings: false,
      miniflare: {
        // Short timers so the hello timeout and expiry run within a test.
        bindings: { HELLO_TIMEOUT_MS: "300", EMPTY_ROOM_MS: "400", ROOM_LIFETIME_MS: "60000" },
      },
    }),
  ],
});
