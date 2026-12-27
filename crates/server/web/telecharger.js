// Fills the download page from the release manifest, /download/latest.json:
// the Windows installer, and the Linux and Android games and the
// companion, a phone's app, when the release has them. On an Android
// device, Android's come first: the game on a tablet, the companion on a
// phone.
// Without it (no release yet, or no JavaScript) the page keeps its default
// text and link.
"use strict";

const megabytes = (bytes) =>
  t("download.megabytes", { n: (bytes / 1048576).toLocaleString(LOCALE, { maximumFractionDigits: 0 }) });

// The file of the release for a platform, served by this site: never a
// link the manifest could point elsewhere.
function assetOf(release, platform) {
  const asset = release.assets && release.assets[platform];
  if (!asset) return null;
  const url = new URL(asset.url, location.href);
  if (url.origin !== location.origin || !url.pathname.startsWith("/download/")) return null;
  return { path: url.pathname, size: asset.size, sha256: asset.sha256 };
}

// Its button and what it is: the version, the size, the date, the hash.
function showAsset(release, asset, link, details, companion) {
  link.href = asset.path;
  const said = { version: release.version, size: megabytes(asset.size) };
  link.textContent = companion ? t("download.button_companion", said) : t("download.button", said);
  const date = new Date(release.published_at);
  const hash = asset.sha256;
  details.textContent = isNaN(date)
    ? t("download.details", { hash })
    : t("download.details_dated", { date: date.toLocaleDateString(LOCALE, { dateStyle: "long" }), hash });
  link.parentElement.hidden = false;
  details.hidden = false;
}

async function showRelease() {
  const response = await fetch("/download/latest.json", { cache: "no-cache" });
  if (!response.ok) return;
  const release = await response.json();
  if (typeof release.version !== "string") return;

  // The source of exactly this version, as the licence asks.
  if (/^\d+\.\d+\.\d+$/.test(release.version)) {
    document.getElementById("source").href =
      `https://gitlab.sw-servers.net/swenske/rustine/-/tree/v${release.version}`;
  }

  const windows = assetOf(release, "windows-x86_64");
  if (windows) {
    showAsset(release, windows, document.getElementById("installer"), document.getElementById("details"));
    // An installer that carries something that is not free software says so.
    if (Array.isArray(release.contains) && release.contains.includes("nvidia-dlss")) {
      document.getElementById("dlss").hidden = false;
    }
    document.getElementById("none").hidden = true;
  }

  const linux = assetOf(release, "linux-x86_64");
  if (linux) {
    showAsset(release, linux, document.getElementById("archive"), document.getElementById("linux-details"));
    document.getElementById("linux-none").hidden = true;
    document.getElementById("linux-notes").hidden = false;
  }

  const android = assetOf(release, "android-arm64");
  if (android) {
    showAsset(release, android, document.getElementById("apk"), document.getElementById("android-details"));
    document.getElementById("android-none").hidden = true;
    document.getElementById("android-notes").hidden = false;
  }

  const companion = assetOf(release, "companion-android-arm64");
  if (companion) {
    showAsset(release, companion, document.getElementById("companion-apk"),
      document.getElementById("companion-details"), true);
    document.getElementById("companion-none").hidden = true;
    document.getElementById("companion-notes").hidden = false;
  }
}

// Whoever visits from a tablet sees its game first, and from a phone
// (Chrome says "Mobile" there, and not on a tablet) the companion before
// it.
if (/Android/i.test(navigator.userAgent)) {
  const android = document.getElementById("android");
  const windows = document.getElementById("windows");
  windows.parentNode.insertBefore(android, windows);
  if (/Mobile/i.test(navigator.userAgent)) {
    android.parentNode.insertBefore(document.getElementById("companion"), android);
  }
}

// And from an iPhone or an iPad, what there is for them: the companion
// as a web app.
if (/iPhone|iPad|iPod/i.test(navigator.userAgent)) {
  const windows = document.getElementById("windows");
  windows.parentNode.insertBefore(document.getElementById("iphone"), windows);
}

showRelease().catch(() => {});
