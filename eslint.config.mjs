import html from "@html-eslint/eslint-plugin";
import parser from "@html-eslint/parser";

export default [{
  files: ["**/*.html"],
  plugins: { "@html-eslint": html },
  languageOptions: {
    parser,
    parserOptions: { templateEngineSyntax: parser.TEMPLATE_ENGINE_SYNTAX.NUNJUCKS },
  },
  rules: {
    "@html-eslint/no-restricted-attr-values": ["warn", {
      attrPatterns: ["^class$"],
      attrValuePatterns: ["(?:^|[\\s:])!?btn-outline(?=[\\s!{]|$)"],
      message: "Choose the documented button variant for this action, or record the reason for an outline button.",
    }],
  },
}];
