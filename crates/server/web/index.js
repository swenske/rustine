// The home page's rows of posters: the routes' in an order drawn at random
// each time the page loads, every row scrolled sideways by its chevrons (a
// view at a time) as well as by a finger or a trackpad; and its pictures,
// one after the other where a place has several.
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

// A place of the page with several pictures (the server's administrators
// gave them; `data-shots`, a list of [src, srcset, alt] from the one shown
// on) shows the next every few seconds, one fading into the other: while
// the reader looks at it, and not for one who asks for less motion.
for (const picture of document.querySelectorAll("img.shot[data-shots]")) {
  let shots = [];
  try {
    shots = JSON.parse(picture.dataset.shots);
  } catch {
    // Not a list: the picture stays.
  }
  if (!smooth || shots.length < 2) continue;
  let at = 0;
  setInterval(() => {
    const box = picture.getBoundingClientRect();
    if (document.hidden || box.bottom < 0 || box.top > window.innerHeight) return;
    const [src, srcset, alt] = shots[(at + 1) % shots.length];
    // The next one fetched first, then shown at once.
    const next = new Image();
    next.addEventListener("load", () => {
      picture.classList.add("turning");
      setTimeout(() => {
        if (srcset) picture.srcset = srcset;
        else picture.removeAttribute("srcset");
        picture.src = src;
        picture.alt = alt;
        picture.classList.remove("turning");
        at = (at + 1) % shots.length;
      }, 450);
    });
    if (srcset) {
      next.sizes = picture.sizes;
      next.srcset = srcset;
    }
    next.src = src;
  }, 9000);
}

// A poster clicked opens large over the page, the page darkened behind
// it (a link to the large picture where scripts do not run); a click, the
// cross or Escape closes it.
const lightbox = document.getElementById("lightbox");
let large = null;
for (const link of document.querySelectorAll(".gallery a.poster")) {
  link.addEventListener("click", (event) => {
    event.preventDefault();
    const small = link.querySelector("img");
    if (!large) {
      large = new Image(1320, 1867);
      lightbox.prepend(large);
    }
    // The small picture until the large one has come.
    large.src = small.currentSrc || small.src;
    large.src = link.href;
    large.alt = small.alt;
    lightbox.setAttribute("aria-label", small.alt);
    lightbox.showModal();
  });
}
lightbox.addEventListener("click", () => lightbox.close());
