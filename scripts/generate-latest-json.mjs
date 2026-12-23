import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

function parseArgs(argv) {
  const args = {};
  for (let i = 0; i < argv.length; i++) {
    const token = argv[i];
    if (!token.startsWith("--")) continue;
    const key = token.slice(2);
    const value = argv[i + 1];
    if (value === undefined || value.startsWith("--")) {
      args[key] = "true";
    } else {
      args[key] = value;
      i++;
    }
  }
  return args;
}

function readSig(sigsDir, filename) {
  const fullPath = path.join(sigsDir, filename);
  if (!fs.existsSync(fullPath)) return null;
  const content = fs.readFileSync(fullPath, "utf8").trim();
  return content.length > 0 ? content : null;
}

function findAssetUrl(assets, predicate) {
  const match = assets.find((asset) => {
    if (!asset || typeof asset.name !== "string" || typeof asset.browser_download_url !== "string") {
      return false;
    }
    if (asset.name.endsWith(".sig")) return false;
    return predicate(asset.name);
  });
  return match ? match.browser_download_url : null;
}

export function normalizeAssetUrl(url, tag) {
  return url.replace(/\/releases\/download\/untagged-[^/]+\//, `/releases/download/${tag}/`);
}

export function buildLatestJson({ version, tag, sigsDir, assets, notes, pubDate }) {
  if (!version || typeof version !== "string" || !version.trim()) {
    throw new Error("Missing required --version");
  }
  const cleanVersion = version.trim().replace(/^v/, "");
  const resolvedTag = (typeof tag === "string" && tag.trim()) ? tag.trim() : `v${cleanVersion}`;
  if (!Array.isArray(assets)) {
    throw new Error("assets must be an array");
  }

  const findNormalizedUrl = (predicate) => {
    const raw = findAssetUrl(assets, predicate);
    if (!raw) return null;
    const normalized = normalizeAssetUrl(raw, resolvedTag);
    if (normalized.includes("/untagged-")) {
      throw new Error(`Normalized URL still contains draft untagged segment: ${normalized}`);
    }
    return normalized;
  };

  const winNsisSig = readSig(sigsDir, "windows-x86_64-nsis.sig");
  const winNsisUrl = findNormalizedUrl((n) => n.endsWith("-setup.exe"));

  const winMsiSig = readSig(sigsDir, "windows-x86_64-msi.sig");
  const winMsiUrl = findNormalizedUrl((n) => n.endsWith(".msi"));

  const macArmSig = readSig(sigsDir, "darwin-aarch64.sig");
  const macArmUrl = findNormalizedUrl((n) => n.endsWith("aarch64.app.tar.gz"));

  const macX64Sig = readSig(sigsDir, "darwin-x86_64.sig");
  const macX64Url = findNormalizedUrl(
    (n) => n.endsWith("x64.app.tar.gz") || n.endsWith("x86_64.app.tar.gz"),
  );

  const missing = [];
  if (!winNsisSig || !winNsisUrl) missing.push("windows-x86_64 (NSIS -setup.exe + .sig)");
  if (!macArmSig || !macArmUrl) missing.push("darwin-aarch64 (aarch64.app.tar.gz + .sig)");
  if (!macX64Sig || !macX64Url) missing.push("darwin-x86_64 (x64.app.tar.gz + .sig)");

  if (missing.length > 0) {
    throw new Error(`Missing required updater platform artifacts: ${missing.join(", ")}`);
  }

  const platforms = {
    "windows-x86_64": {
      signature: winNsisSig,
      url: winNsisUrl,
    },
    "windows-x86_64-nsis": {
      signature: winNsisSig,
      url: winNsisUrl,
    },
  };

  if (winMsiSig && winMsiUrl) {
    platforms["windows-x86_64-msi"] = {
      signature: winMsiSig,
      url: winMsiUrl,
    };
  }

  platforms["darwin-aarch64"] = {
    signature: macArmSig,
    url: macArmUrl,
  };
  platforms["darwin-x86_64"] = {
    signature: macX64Sig,
    url: macX64Url,
  };

  return {
    version: cleanVersion,
    notes: notes ?? "",
    pub_date: pubDate ?? new Date().toISOString(),
    platforms,
  };
}

function main() {
  const args = parseArgs(process.argv.slice(2));
  const version = args.version;
  const sigsDir = args["sigs-dir"];
  const assetsJsonPath = args["assets-json"];
  const outPath = args.out;

  if (!version || !sigsDir || !assetsJsonPath || !outPath) {
    console.error(
      "Usage: node scripts/generate-latest-json.mjs --version <ver> --sigs-dir <dir> --assets-json <file> --out <file> [--tag <tag>] [--notes <text>] [--pub-date <iso>]",
    );
    process.exit(1);
  }

  const releaseData = JSON.parse(fs.readFileSync(assetsJsonPath, "utf8"));
  const assets = Array.isArray(releaseData) ? releaseData : releaseData.assets;
  const tag = args.tag ?? (typeof releaseData.tag_name === "string" ? releaseData.tag_name : undefined);
  const notes = args.notes ?? (typeof releaseData.body === "string" ? releaseData.body : "");
  const manifest = buildLatestJson({
    version,
    tag,
    sigsDir,
    assets,
    notes,
    pubDate: args["pub-date"],
  });

  fs.mkdirSync(path.dirname(path.resolve(outPath)), { recursive: true });
  fs.writeFileSync(outPath, `${JSON.stringify(manifest, null, 2)}\n`, "utf8");
  console.log(
    `Generated ${outPath} for v${manifest.version} with platforms: ${Object.keys(manifest.platforms).join(", ")}`,
  );
}

const isDirectRun =
  process.argv[1] && path.resolve(process.argv[1]) === path.resolve(fileURLToPath(import.meta.url));
if (isDirectRun) {
  main();
}
