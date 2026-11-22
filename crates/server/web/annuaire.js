// The directory of instances, when this server keeps one: the list for
// everyone, and a form to propose an instance for whoever is logged in.
"use strict";

async function start() {
  const answer = await directory("GET", "/instances");
  if (answer.status !== 200) return show("none");
  const list = document.getElementById("instances");
  list.replaceChildren();
  for (const instance of answer.body) {
    const item = element("li");
    const title = element("p", "who");
    title.append(element("strong", null, `@${instance.handle}`), ` · ${instance.name}`);
    item.append(title);
    // Only ever a link to an https address, shown for what it is.
    if (/^https:\/\/[a-z0-9.:-]+$/.test(instance.url)) {
      const link = element("a", null, instance.url.replace("https://", ""));
      link.href = instance.url;
      link.rel = "noopener";
      const line = element("p", "meta");
      line.append(link);
      item.append(line);
    }
    if (instance.description) item.append(element("p", null, instance.description));
    list.append(item);
  }
  show("directory");
  const me = await api("GET", "/me");
  show(me.status === 200 ? "propose" : "need-login");
}

// The listing an instance's server prints (`rustine-server identity`),
// as pasted: with or without its "listing:" in front.
function listingOf(text) {
  const json = text.trim().replace(/^listing:\s*/, "");
  if (!json) return { listing: null };
  try {
    return { listing: JSON.parse(json) };
  } catch {
    return { problem: t("directory.listing_bad") };
  }
}

onSubmit(document.getElementById("propose"), async (form) => {
  const { listing, problem } = listingOf(form.get("listing"));
  if (problem) return problem;
  const answer = await directory("POST", "/instances", {
    handle: form.get("handle").trim().toLowerCase(),
    name: form.get("name").trim(),
    url: form.get("url").trim().replace(/\/+$/, ""),
    description: form.get("description").trim(),
    listing,
  });
  if (answer.status !== 201) return refusal(answer);
  hide("propose");
  show("proposed");
  return null;
});

start().catch(() => show("none"));
