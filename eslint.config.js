import js from "@eslint/js";
import globals from "globals";
import reactHooks from "eslint-plugin-react-hooks";
import reactRefresh from "eslint-plugin-react-refresh";
import tseslint from "typescript-eslint";

// Physical-direction Tailwind utilities break RTL. Use logical ones instead:
// ps-/pe-, ms-/me-, start-/end-, text-start/text-end, border-s/border-e, rounded-s/e.
const PHYSICAL_DIRECTION =
  /(?:^|[\s"'`:])-?(?:pl|pr|ml|mr|left|right|border-l|border-r|rounded-l|rounded-r|rounded-tl|rounded-tr|rounded-bl|rounded-br|text-left|text-right|scroll-ml|scroll-mr|scroll-pl|scroll-pr)(?:-|$|[\s"'`])/;

const noPhysicalDirection = {
  meta: { type: "problem", messages: { rtl: "Use a logical (RTL-safe) utility instead of '{{cls}}'." } },
  create(context) {
    const check = (node, value) => {
      if (typeof value !== "string") return;
      const m = value.match(PHYSICAL_DIRECTION);
      if (m) context.report({ node, messageId: "rtl", data: { cls: m[0].trim() } });
    };
    return {
      JSXAttribute(node) {
        if (node.name.name !== "className" || !node.value) return;
        if (node.value.type === "Literal") check(node, node.value.value);
      },
      TemplateElement(node) {
        check(node, node.value.cooked);
      },
      "CallExpression[callee.name=/^(cn|cva|clsx)$/] Literal"(node) {
        check(node, node.value);
      },
    };
  },
};

export default tseslint.config(
  { ignores: ["dist", "src-tauri", "node_modules", "src/components/ui"] },
  {
    extends: [js.configs.recommended, ...tseslint.configs.recommended],
    files: ["**/*.{ts,tsx}"],
    languageOptions: { ecmaVersion: 2023, globals: globals.browser },
    plugins: {
      "react-hooks": reactHooks,
      "react-refresh": reactRefresh,
      bowerly: { rules: { "no-physical-direction": noPhysicalDirection } },
    },
    rules: {
      ...reactHooks.configs.recommended.rules,
      "react-refresh/only-export-components": ["warn", { allowConstantExport: true }],
      "bowerly/no-physical-direction": "error",
    },
  },
);
