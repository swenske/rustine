// Fills the download page from the release manifest, /download/latest.json.
// Without it (no release yet, or no JavaScript) the page keeps its default
// text and link.
"use strict";

const megabytes = (bytes) =>
  t("download.megabytes", { n: (bytes / 1048576).toLocaleString(LOCALE, { maximumFractionDigits: 0 }) });

async function showRelease() {
  const response = await fetch("/download/latest.json", { cache: "no-cache" });
  if (!response.ok) return;
  const release = await response.json();
  const asset = release.assets && release.assets["windows-x86_64"];
  if (!asset || typeof release.version !== "string") return;

  // Only a download from this site: never a link the manifest could point
  // elsewhere.
  const url = new URL(asset.url, location.href);
  if (url.origin !== location.origin || !url.pathname.startsWith("/download/")) return;

  const link = document.getElementById("installer");
  link.href = url.pathname;
  link.textContent = t("download.button", { version: release.version, size: megabytes(asset.size) });

  const details = document.getElementById("details");
  const date = new Date(release.published_at);
  const hash = asset.sha256;
  details.textContent = isNaN(date)
    ? t("download.details", { hash })
    : t("download.details_dated", { date: date.toLocaleDateString(LOCALE, { dateStyle: "long" }), hash });

  // The source of exactly this version, as the licence asks.
  if (/^\d+\.\d+\.\d+$/.test(release.version)) {
    document.getElementById("source").href =
      `https://gitlab.sw-servers.net/swenske/rustine/-/tree/v${release.version}`;
  }

  // An installer that carries something that is not free software says so.
  if (Array.isArray(release.contains) && release.contains.includes("nvidia-dlss")) {
    document.getElementById("dlss").hidden = false;
  }

  document.getElementById("none").hidden = true;
  document.getElementById("release").hidden = false;
  details.hidden = false;
}

showRelease().catch(() => {});
