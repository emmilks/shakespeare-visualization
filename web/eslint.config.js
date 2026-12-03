// ESLint flat config.
// - Everything: the recommended JavaScript and typescript-eslint rules.
// - App code (src/): also the type-aware rules (recommendedTypeChecked), which
//   catch unsafe `any`, unhandled promises and detached methods.
import js from "@eslint/js";
import globals from "globals";
import tseslint from "typescript-eslint";

export default tseslint.config(
  // Generated or built output.
  { ignores: ["dist/", "src/wasm/", "test-results/", "playwright-report/", "coverage/"] },
  js.configs.recommended,
  tseslint.configs.recommended,
  {
    files: ["**/*.ts"],
    languageOptions: { globals: { ...globals.browser } },
  },
  {
    files: ["src/**/*.ts"],
    extends: [tseslint.configs.recommendedTypeChecked],
    languageOptions: {
      parserOptions: { projectService: true, tsconfigRootDir: import.meta.dirname },
    },
  },
  {
    // Config files, scripts and the Playwright runner run in Node.
    files: ["*.config.ts", "*.config.js", "e2e/**/*.ts", "scripts/**/*.mjs"],
    languageOptions: { globals: { ...globals.node } },
  },
);
