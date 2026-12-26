import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, renameSync, rmSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

const version = "0.2.1";
const checksums = {
  darwin_amd64: "98884b82805c7d8591773b2bd50fcd096636c2924f6c18e58cca8af60f475876",
  darwin_arm64: "c5434983ae550b00f8cb4d8660f5d4f71556a493a9c018bac9379b85003b2738",
  linux_amd64: "0c1913886e60eabad5b96b3d9968dadb14e7c9b73ac4e538cd94bb789e392282",
  linux_arm64: "b8aea9a58c8387c705390a6c53f2e8b65b611b666f2d824d1f0d45602df1fb77",
};

export function daisyBinary() {
  const platform = `${process.platform}_${process.arch === "x64" ? "amd64" : process.arch}`;
  const checksum = checksums[platform];
  if (!checksum) throw new Error(`daisyui-lint has no pinned release for ${platform}`);

  const cache = fileURLToPath(new URL("../../.task/ui-lint/", import.meta.url));
  const binary = join(cache, `daisyui-lint-${version}-${platform}`);
  if (existsSync(binary)) return binary;

  mkdirSync(cache, { recursive: true });
  const temporary = mkdtempSync(join(cache, "install-"));
  try {
    const filename = `daisyui-lint_${version}_${platform}.tar.gz`;
    const archive = join(temporary, filename);
    const url = `https://github.com/calionauta/daisyui-lint/releases/download/v${version}/${filename}`;
    execFileSync("curl", [
      "--fail", "--silent", "--show-error", "--location", "--retry", "2",
      "--max-time", "60", "--output", archive, url,
    ], { stdio: "inherit" });
    const actual = createHash("sha256").update(readFileSync(archive)).digest("hex");
    if (actual !== checksum) throw new Error(`SHA-256 mismatch for ${filename}`);
    execFileSync("tar", ["-xzf", archive, "-C", temporary, "daisyui-lint"]);
    renameSync(join(temporary, "daisyui-lint"), binary);
    return binary;
  } finally {
    rmSync(temporary, { recursive: true, force: true });
  }
}
