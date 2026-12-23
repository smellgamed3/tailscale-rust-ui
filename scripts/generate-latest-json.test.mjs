import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import test from "node:test";
import { buildLatestJson } from "./generate-latest-json.mjs";

function makeTempSigs(files) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "ts-ui-sigs-"));
  for (const [name, content] of Object.entries(files)) {
    fs.writeFileSync(path.join(dir, name), content, "utf8");
  }
  return dir;
}

const BASE_ASSETS = [
  {
    name: "Tailscale.Rust.UI_0.5.0_x64-setup.exe.sig",
    browser_download_url: "https://example.com/setup.exe.sig",
  },
  {
    name: "Tailscale.Rust.UI_0.5.0_x64-setup.exe",
    browser_download_url: "https://example.com/Tailscale.Rust.UI_0.5.0_x64-setup.exe",
  },
  {
    name: "Tailscale.Rust.UI_0.5.0_x64_en-US.msi",
    browser_download_url: "https://example.com/Tailscale.Rust.UI_0.5.0_x64_en-US.msi",
  },
  {
    name: "Tailscale.Rust.UI_aarch64.app.tar.gz.sig",
    browser_download_url: "https://example.com/aarch64.tar.gz.sig",
  },
  {
    name: "Tailscale.Rust.UI_aarch64.app.tar.gz",
    browser_download_url: "https://example.com/Tailscale.Rust.UI_aarch64.app.tar.gz",
  },
  {
    name: "Tailscale.Rust.UI_x64.app.tar.gz",
    browser_download_url: "https://example.com/Tailscale.Rust.UI_x64.app.tar.gz",
  },
];

test("builds full latest.json with NSIS, MSI, and macOS platforms and ignores .sig assets", () => {
  const sigsDir = makeTempSigs({
    "windows-x86_64-nsis.sig": "sig-win-nsis\n",
    "windows-x86_64-msi.sig": "sig-win-msi\n",
    "darwin-aarch64.sig": "sig-mac-arm\n",
    "darwin-x86_64.sig": "sig-mac-x64\n",
  });
  try {
    const manifest = buildLatestJson({
      version: "v0.5.0",
      sigsDir,
      assets: BASE_ASSETS,
      notes: "Release notes",
      pubDate: "2026-12-23T12:00:00Z",
    });

    assert.equal(manifest.version, "0.5.0");
    assert.equal(manifest.notes, "Release notes");
    assert.equal(manifest.pub_date, "2026-12-23T12:00:00Z");
    assert.deepEqual(Object.keys(manifest.platforms).sort(), [
      "darwin-aarch64",
      "darwin-x86_64",
      "windows-x86_64",
      "windows-x86_64-msi",
      "windows-x86_64-nsis",
    ]);
    assert.equal(
      manifest.platforms["windows-x86_64"].url,
      "https://example.com/Tailscale.Rust.UI_0.5.0_x64-setup.exe",
    );
    assert.equal(manifest.platforms["windows-x86_64"].signature, "sig-win-nsis");
    assert.equal(manifest.platforms["windows-x86_64-msi"].signature, "sig-win-msi");
    assert.equal(manifest.platforms["darwin-aarch64"].signature, "sig-mac-arm");
    assert.equal(manifest.platforms["darwin-x86_64"].signature, "sig-mac-x64");
  } finally {
    fs.rmSync(sigsDir, { recursive: true, force: true });
  }
});

test("omits optional MSI platform when MSI signature is missing", () => {
  const sigsDir = makeTempSigs({
    "windows-x86_64-nsis.sig": "sig-win-nsis",
    "darwin-aarch64.sig": "sig-mac-arm",
    "darwin-x86_64.sig": "sig-mac-x64",
  });
  try {
    const manifest = buildLatestJson({
      version: "0.5.0",
      sigsDir,
      assets: BASE_ASSETS,
    });
    assert.equal(manifest.platforms["windows-x86_64-msi"], undefined);
    assert.ok(manifest.platforms["windows-x86_64"]);
  } finally {
    fs.rmSync(sigsDir, { recursive: true, force: true });
  }
});

test("throws when a required platform signature is missing or empty", () => {
  const sigsDir = makeTempSigs({
    "windows-x86_64-nsis.sig": "sig-win-nsis",
    "darwin-aarch64.sig": "   \n",
    "darwin-x86_64.sig": "sig-mac-x64",
  });
  try {
    assert.throws(
      () =>
        buildLatestJson({
          version: "0.5.0",
          sigsDir,
          assets: BASE_ASSETS,
        }),
      /darwin-aarch64/,
    );
  } finally {
    fs.rmSync(sigsDir, { recursive: true, force: true });
  }
});

test("normalizes draft untagged download URLs to the release tag", () => {
  const sigsDir = makeTempSigs({
    "windows-x86_64-nsis.sig": "sig-win-nsis",
    "windows-x86_64-msi.sig": "sig-win-msi",
    "darwin-aarch64.sig": "sig-mac-arm",
    "darwin-x86_64.sig": "sig-mac-x64",
  });
  const draftAssets = [
    {
      name: "Tailscale.Rust.UI_0.5.0_x64-setup.exe",
      browser_download_url:
        "https://github.com/smellgamed3/tailscale-rust-ui/releases/download/untagged-abd22f770f0a01af9669/Tailscale.Rust.UI_0.5.0_x64-setup.exe",
    },
    {
      name: "Tailscale.Rust.UI_0.5.0_x64_en-US.msi",
      browser_download_url:
        "https://github.com/smellgamed3/tailscale-rust-ui/releases/download/untagged-abd22f770f0a01af9669/Tailscale.Rust.UI_0.5.0_x64_en-US.msi",
    },
    {
      name: "Tailscale.Rust.UI_aarch64.app.tar.gz",
      browser_download_url:
        "https://github.com/smellgamed3/tailscale-rust-ui/releases/download/untagged-abd22f770f0a01af9669/Tailscale.Rust.UI_aarch64.app.tar.gz",
    },
    {
      name: "Tailscale.Rust.UI_x64.app.tar.gz",
      browser_download_url:
        "https://github.com/smellgamed3/tailscale-rust-ui/releases/download/untagged-abd22f770f0a01af9669/Tailscale.Rust.UI_x64.app.tar.gz",
    },
  ];
  try {
    const manifest = buildLatestJson({
      version: "0.5.0",
      tag: "v0.5.0",
      sigsDir,
      assets: draftAssets,
    });
    for (const entry of Object.values(manifest.platforms)) {
      assert.equal(entry.url.includes("untagged-"), false);
      assert.ok(entry.url.includes("/releases/download/v0.5.0/"));
    }
  } finally {
    fs.rmSync(sigsDir, { recursive: true, force: true });
  }
});
