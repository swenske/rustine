// The home page's rows of posters: the routes' in an order drawn at random
// each time the page loads, every row scrolled sideways by its chevrons (a
// view at a time) as well as by a finger or a trackpad.
"use strict";

const routes = document.getElementById("routes");
const posters = [...routes.children];
// Every order as likely as the others.
for (let k = posters.length - 1; k > 0; k -= 1) {
  const other = Math.floor(Math.random() * (k + 1));
  [posters[k], posters[other]] = [posters[other], posters[k]];
}
routes.replaceChildren(...posters);
// A row snaps to the poster it last stood on, wherever that went: back to
// the start, on the first of the new order.
routes.scrollLeft = 0;

const smooth = !window.matchMedia("(prefers-reduced-motion: reduce)").matches;

for (const carousel of document.querySelectorAll(".carousel")) {
  const row = carousel.querySelector(".gallery");
  const previous = carousel.querySelector(".chevron.prev");
  const next = carousel.querySelector(".chevron.next");
  // The chevrons only where the row is wider than its view, each of them
  // off at its end.
  const update = () => {
    const wider = row.scrollWidth > row.clientWidth + 1;
    previous.hidden = !wider;
    next.hidden = !wider;
    previous.disabled = row.scrollLeft <= 1;
    next.disabled = row.scrollLeft + row.clientWidth >= row.scrollWidth - 1;
  };
  const step = (direction) => {
    row.scrollBy({ left: direction * row.clientWidth, behavior: smooth ? "smooth" : "auto" });
  };
  previous.addEventListener("click", () => step(-1));
  next.addEventListener("click", () => step(1));
  row.addEventListener("scroll", update, { passive: true });
  window.addEventListener("resize", update);
  carousel.classList.add("ready");
  update();
}
