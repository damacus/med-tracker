import { spawnSync } from "node:child_process";
import { lstatSync, mkdirSync, readdirSync, renameSync, rmSync, writeFileSync } from "node:fs";
import { dirname, isAbsolute, join, relative, resolve, sep } from "node:path";
import { fileURLToPath } from "node:url";
import { ESLint } from "eslint";
import stylelint from "stylelint";
import eslintConfig from "../../eslint.config.mjs";
import stylelintConfig from "../../stylelint.config.mjs";
import { daisyBinary } from "./daisyui.mjs";

const checkout = fileURLToPath(new URL("../../", import.meta.url));
const report = process.env.UI_LINT_REPORT || join(checkout, ".task/ui-lint/report.json");

function sourceFiles(root, directory, extension, generated = []) {
  let path = root;
  for (const part of directory.split("/")) {
    path = join(path, part);
    if (!lstatSync(path, { throwIfNoEntry: false })?.isDirectory()) {
      throw new Error(`Expected a regular source directory at ${path}`);
    }
  }
  const files = [];
  const directories = [path];
  for (const directoryPath of directories) {
    for (const entry of readdirSync(directoryPath, { withFileTypes: true })) {
      const entryPath = join(directoryPath, entry.name);
      if (entry.isDirectory()) {
        directories.push(entryPath);
      } else if (entry.isFile() && entry.name.endsWith(extension)) {
        const file = relative(root, entryPath);
        if (!generated.includes(file)) files.push(file);
      }
    }
  }
  if (!files.length) throw new Error(`No ${extension} files in ${path}`);
  return files.sort();
}

function warning(tool, root, file, line, rule, message) {
  if (typeof file !== "string" || !file ||
      !Number.isInteger(line) || line < 1 ||
      typeof rule !== "string" || !rule ||
      typeof message !== "string" || !message) {
    throw new Error(`${tool} returned an invalid diagnostic`);
  }
  const name = relative(root, resolve(root, file));
  if (!name || name === ".." || name.startsWith(`..${sep}`) || isAbsolute(name)) {
    throw new Error(`${tool} returned a diagnostic outside ${root}`);
  }
  return { file: name, line, rule, message };
}

async function lintCss(root, files) {
  const result = await stylelint.lint({ cwd: root, config: stylelintConfig, files });
  if (result.errored) {
    const diagnostics = result.results.flatMap((file) => file.warnings
      .filter(({ severity }) => severity === "error")
      .map(({ line, rule, text }) => `${file.source}:${line} ${text} [${rule}]`));
    throw new Error(`Stylelint failed\n${diagnostics.join("\n")}`);
  }
  return result.results.flatMap(({ source, warnings, invalidOptionWarnings }) => {
    if (invalidOptionWarnings.length) {
      throw new Error(`Stylelint: ${invalidOptionWarnings.map(({ text }) => text).join("\n")}`);
    }
    return warnings.map(({ line, rule, text }) => warning("Stylelint", root, source, line, rule, text));
  });
}

async function lintTemplates(root, files) {
  const eslint = new ESLint({ cwd: root, overrideConfigFile: true, overrideConfig: eslintConfig });
  const results = await eslint.lintFiles(files);
  return results.flatMap(({ filePath, messages }) => messages.map(({ fatal, line, ruleId, message }) => {
    if (fatal || !ruleId) throw new Error(`HTML ESLint: ${filePath}:${line} ${message}`);
    return warning("HTML ESLint", root, filePath, line, ruleId, message);
  }));
}

export function decodeDaisyWarnings(root, output) {
  let diagnostics;
  try {
    diagnostics = JSON.parse(output);
  } catch (error) {
    throw new Error("daisyui-lint returned invalid JSON", { cause: error });
  }
  if (!Array.isArray(diagnostics)) throw new Error("daisyui-lint did not return a diagnostics array");
  return diagnostics.map((item) => {
    const { file, line, code, message } = item ?? {};
    if (typeof code !== "string" || !code) throw new Error("daisyui-lint returned an invalid rule code");
    return warning("daisyui-lint", root, file, line, `daisyui-lint/${code}`, message);
  });
}

function lintDaisy(root, css, templates) {
  const result = spawnSync(daisyBinary(),
    ["--format", "json", "--css", css.join(","), ...templates],
    { cwd: root, encoding: "utf8", maxBuffer: 32 * 1024 * 1024 });
  if (result.error) throw result.error;
  if (result.status !== 0 && result.status !== 1) {
    throw new Error(`daisyui-lint exited with ${result.signal ?? result.status}\n${result.stderr}`);
  }
  const diagnostics = decodeDaisyWarnings(root, result.stdout);
  if (result.status === 1 && !diagnostics.length) {
    throw new Error(`daisyui-lint exited with no diagnostics\n${result.stderr}`);
  }
  return diagnostics;
}

export async function collectWarnings(root, scope) {
  const css = scope !== "templates"
    ? sourceFiles(root, "assets/static/css", ".css", ["assets/static/css/compiled.css"]) : [];
  const templates = scope !== "css" ? sourceFiles(root, "assets/views", ".html") : [];
  const results = await Promise.all([
    scope === "all" || scope === "css" ? lintCss(root, css) : [],
    scope === "all" || scope === "templates" ? lintTemplates(root, templates) : [],
    scope === "all" || scope === "daisyui" ? lintDaisy(root, css, templates) : [],
  ]);
  return results.flat().sort((a, b) =>
    a.file.localeCompare(b.file) || a.line - b.line ||
    a.rule.localeCompare(b.rule) || a.message.localeCompare(b.message));
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const scope = process.argv[2] ?? "all";
  if (!["all", "css", "templates", "daisyui"].includes(scope)) {
    throw new Error(`Unknown UI lint scope ${scope}`);
  }
  if (scope === "all") rmSync(report, { force: true });
  const warnings = await collectWarnings(resolve(process.env.UI_LINT_ROOT || checkout), scope);
  for (const { file, line, rule, message } of warnings) {
    console.log(`${file}:${line} warning ${message} [${rule}]`);
  }
  if (scope === "all") {
    mkdirSync(dirname(report), { recursive: true });
    const pending = `${report}.${process.pid}`;
    writeFileSync(pending, `${JSON.stringify(warnings, null, 2)}\n`);
    renameSync(pending, report);
  }
  console.log(`UI lint found ${warnings.length} warning(s).`);
}
