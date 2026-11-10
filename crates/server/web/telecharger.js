// Fills the download page from the release manifest, /download/latest.json.
// Without it (no release yet, or no JavaScript) the page keeps its default
// text and link.
"use strict";

const megabytes = (bytes) =>
  (bytes / 1048576).toLocaleString("fr-FR", { maximumFractionDigits: 0 }) + " Mo";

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
  link.textContent = `Télécharger Rustine ${release.version} (${megabytes(asset.size)})`;

  const details = document.getElementById("details");
  const date = new Date(release.published_at);
  const when = isNaN(date) ? "" : `Version du ${date.toLocaleDateString("fr-FR", { dateStyle: "long" })}. `;
  details.textContent = `${when}Empreinte SHA-256 : ${asset.sha256}`;

  // The source of exactly this version, as the licence asks.
  if (/^\d+\.\d+\.\d+$/.test(release.version)) {
    document.getElementById("source").href =
      `https://gitlab.sw-servers.net/swenske/rustine/-/tree/v${release.version}`;
  }

  document.getElementById("none").hidden = true;
  document.getElementById("release").hidden = false;
  details.hidden = false;
}

showRelease().catch(() => {});
