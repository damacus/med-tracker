export default {
  defaultSeverity: "warning",
  rules: {
    "rule-selector-property-disallowed-list": [{
      "/\\.btn(?![\\w-])/": [
        "block-size", "border-radius", "font-size", "height", "line-height",
        "min-block-size", "min-height", "/^padding(?:-|$)/",
      ],
      "/\\.breadcrumbs(?![\\w-]).*::?before\\b/": [
        "content", "display", "visibility", "opacity", "border", "border-width",
      ],
    }, { message: "%s overrides %s. Prefer the native DaisyUI styling." }],
    "declaration-no-important": [true, {
      message: "Review whether !important is required here.",
    }],
    "color-no-hex": [true, {
      message: "Use a semantic colour token in place of %s where one exists.",
    }],
  },
  overrides: [{
    files: [
      "assets/static/css/gp-appointment.css",
      "assets/static/css/person-avatars.css",
      "assets/static/css/themes.css",
    ],
    rules: { "color-no-hex": null },
  }],
};
