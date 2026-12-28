import { defineConfig } from "vitest/config";

// The web suite covers pure logic only (no DOM): parser, formatting, theme
// resolution, storage allowlist, picker state. Browser behaviour is checked by
// the smoke run against the real server.
export default defineConfig({
  test: {
    environment: "node",
    include: ["src/**/*.test.ts"],
  },
});
