// The home page: of the routes' posters, six shown, drawn at random each
// time the page loads; all of them a click away.
"use strict";

const SHOWN = 6;

const gallery = document.querySelector(".gallery");
const routes = [...gallery.children];
if (routes.length > SHOWN) {
  // Every order as likely as the others.
  for (let k = routes.length - 1; k > 0; k -= 1) {
    const other = Math.floor(Math.random() * (k + 1));
    [routes[k], routes[other]] = [routes[other], routes[k]];
  }
  gallery.replaceChildren(...routes);
  gallery.classList.add("some");
  const all = document.getElementById("all-routes");
  all.hidden = false;
  all.addEventListener("click", () => {
    gallery.classList.remove("some");
    all.hidden = true;
  });
}
