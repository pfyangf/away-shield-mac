#!/usr/bin/env node
// Build the Tauri updater manifest (latest.json) for a GitHub Release.
//
// Usage:
//   node scripts/make-latest-json.mjs \
//     --version 0.1.1 --tag v0.1.1 --repo pfyangf/away-shield-mac \
//     --sig <path to .app.tar.gz.sig> \
//     --assets <path to JSON array from the "list release assets" API> \
//     --out latest.json [--notes "..."] [--pub-date 2026-01-01T00:00:00Z]
//
// The download URL is taken from the Release asset's own browser_download_url,
// so it always matches the name GitHub actually stored (GitHub replaces
// spaces in asset names with dots).
import fs from "node:fs";

function arg(name, fallback) {
  const i = process.argv.indexOf("--" + name);
  if (i >= 0 && i + 1 < process.argv.length) return process.argv[i + 1];
  if (fallback !== undefined) return fallback;
  throw new Error("missing --" + name);
}

const version = arg("version");
const tag = arg("tag");
const repo = arg("repo");
const sigPath = arg("sig");
const assetsPath = arg("assets");
const outPath = arg("out");
const notes = arg("notes", "Away Shield " + version);
const pubDate = arg("pub-date", new Date().toISOString().replace(/\.\d{3}Z$/, "Z"));

if (!/^\d+\.\d+\.\d+$/.test(version)) throw new Error("bad version: " + version);
if (tag !== "v" + version) throw new Error("tag " + tag + " does not match version " + version);
if (!/^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(\.\d+)?(Z|[+-]\d{2}:\d{2})$/.test(pubDate)) {
  throw new Error("pub_date is not RFC 3339: " + pubDate);
}

const signature = fs.readFileSync(sigPath, "utf8").trim();
if (!signature) throw new Error("signature file is empty: " + sigPath);
// Tauri stores the .sig as base64 of a minisign signature.
const decodedSig = Buffer.from(signature, "base64").toString("utf8");
if (!decodedSig.startsWith("untrusted comment:")) {
  throw new Error("signature file is not a base64 minisign signature: " + sigPath);
}

const assets = JSON.parse(fs.readFileSync(assetsPath, "utf8"));
if (!Array.isArray(assets)) throw new Error("assets JSON must be an array");

const archives = assets.filter((a) => typeof a.name === "string" && a.name.endsWith(".app.tar.gz"));
if (archives.length !== 1) {
  throw new Error("expected exactly one .app.tar.gz asset on the release, found " + archives.length);
}
const archive = archives[0];
if (!assets.some((a) => a.name === archive.name + ".sig")) {
  throw new Error("release is missing " + archive.name + ".sig");
}
if (!assets.some((a) => typeof a.name === "string" && a.name.endsWith(".dmg"))) {
  throw new Error("release is missing the .dmg asset");
}

const prefix = "https://github.com/" + repo + "/releases/download/" + tag + "/";
const expectedUrl = prefix + archive.name;
const reportedUrl = archive.browser_download_url;
// Draft releases expose assets under /releases/download/untagged-<id>/<name>.
// After publish those URLs become /releases/download/<tag>/<name>, so write the
// published URL. Only this repo and this archive filename are accepted.
const draftPrefix = "https://github.com/" + repo + "/releases/download/";
let url;
if (reportedUrl === expectedUrl) {
  url = reportedUrl;
} else if (typeof reportedUrl === "string" && reportedUrl.startsWith(draftPrefix) && reportedUrl.endsWith("/" + archive.name)) {
  const draftTag = reportedUrl.slice(draftPrefix.length, reportedUrl.length - archive.name.length - 1);
  if (/^untagged-[0-9a-f]+$/.test(draftTag)) {
    url = expectedUrl;
  }
}
if (!url) {
  throw new Error("updater asset URL does not point at " + prefix + ": " + reportedUrl);
}

const platform = { signature, url };
const manifest = {
  version,
  notes,
  pub_date: pubDate,
  platforms: {
    "darwin-aarch64": { ...platform },
    "darwin-x86_64": { ...platform },
  },
};
fs.writeFileSync(outPath, JSON.stringify(manifest, null, 2) + "\n");
console.log("wrote " + outPath + ": version " + version + ", updater asset " + archive.name);
