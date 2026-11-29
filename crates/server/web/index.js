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

// The page's two pictures, where the server's administrators gave more
// than it shows (`data-shots`, the same list of [src, srcset, alt] at
// both places; `data-at`, which of them each shows): one changes, then
// the other half a turn later, never both at once, each to a picture
// drawn at random among those neither shows, the next fading in over the
// one shown (never the page between them); only a picture the reader
// looks at, and not for one who asks for less motion.
const TURN_MS = 9000;
const places = [...document.querySelectorAll("img.shot[data-shots]")];
let shots = [];
try {
  shots = places.length ? JSON.parse(places[0].dataset.shots) : [];
} catch {
  // Not a list: the pictures stay.
}
if (smooth && shots.length > places.length) {
  // Each picture in a stack, a grid of one cell where what fades in lies
  // over it: both laid out alike, to the fraction of a pixel, so that
  // nothing moves when the one goes and the other stays (measured in
  // whole pixels, the one laid over stood up to a pixel off, and the
  // picture moved back into place as it went).
  for (const picture of places) {
    const stack = document.createElement("span");
    stack.className = "stack";
    picture.replaceWith(stack);
    stack.append(picture);
  }
  const shown = places.map((picture) => Number(picture.dataset.at) || 0);
  let turn = 0;
  setInterval(() => {
    const place = turn % places.length;
    turn += 1;
    const picture = places[place];
    const box = picture.getBoundingClientRect();
    if (document.hidden || box.bottom < 0 || box.top > window.innerHeight) return;
    const free = shots.map((_, k) => k).filter((k) => !shown.includes(k));
    if (!free.length) return;
    const drawn = free[Math.floor(Math.random() * free.length)];
    const [src, srcset, alt] = shots[drawn];
    // Its place is taken now: the other never draws the same meanwhile.
    shown[place] = drawn;
    // Fetched first, then laid over the picture in its stack and faded
    // in; once it covers it, the picture becomes it beneath, and what was
    // laid over goes.
    const next = new Image(
      Number(picture.getAttribute("width")),
      Number(picture.getAttribute("height")),
    );
    next.addEventListener("load", () => {
      next.className = "shot over";
      next.alt = "";
      picture.after(next);
      // Laid down unseen, then shown: the fade is a change it sees.
      next.getBoundingClientRect();
      next.classList.add("shown");
      next.addEventListener(
        "transitionend",
        () => {
          if (srcset) picture.srcset = srcset;
          else picture.removeAttribute("srcset");
          picture.src = src;
          picture.alt = alt;
          picture.decode().catch(() => {}).finally(() => next.remove());
        },
        { once: true },
      );
    });
    if (srcset) {
      next.sizes = picture.sizes;
      next.srcset = srcset;
    }
    next.src = src;
  }, TURN_MS / places.length);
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
