// Framing a picture for the home page (admin.js): the picture chosen is
// drawn on a canvas that is the frame itself, as wide as it is high times
// the home page's ratio; it is dragged under the frame, zoomed by the
// wheel, a slider or the keyboard, and what the frame holds is made a
// picture of the size asked. Nothing leaves the browser but that picture:
// the file chosen is read here, and a canvas writes none of what a camera
// said in it.
"use strict";

// As near as the frame goes: an eighth of the widest it can be.
const CROP_MAX_ZOOM = 8;

// The frame `canvas` shows, `zoom` its slider (1 to CROP_MAX_ZOOM);
// `changed` runs whenever the frame holds something else.
function cropper(canvas, zoom, changed) {
  const context = canvas.getContext("2d");
  const ratio = canvas.width / canvas.height;
  let image = null;
  // What of the picture the frame holds, in the picture's pixels: its left
  // and top, and its width (its height follows).
  let view = null;

  // The widest frame the picture has room for.
  const widest = () => (image.width / image.height > ratio ? image.height * ratio : image.width);

  const draw = () => {
    context.clearRect(0, 0, canvas.width, canvas.height);
    if (!image) return;
    context.imageSmoothingQuality = "high";
    context.drawImage(image, view.x, view.y, view.width, view.width / ratio, 0, 0, canvas.width, canvas.height);
  };

  // The frame kept inside the picture, then shown.
  const settle = () => {
    view.width = Math.min(widest(), Math.max(widest() / CROP_MAX_ZOOM, view.width));
    view.x = Math.min(image.width - view.width, Math.max(0, view.x));
    view.y = Math.min(image.height - view.width / ratio, Math.max(0, view.y));
    zoom.value = String(widest() / view.width);
    draw();
    if (changed) changed();
  };

  // Zooms to `factor`, the point of the frame at (`fx`, `fy`), each from
  // 0 to 1, staying where it is.
  const zoomTo = (factor, fx = 0.5, fy = 0.5) => {
    const width = widest() / Math.min(CROP_MAX_ZOOM, Math.max(1, factor));
    view.x += fx * (view.width - width);
    view.y += fy * (view.width - width) / ratio;
    view.width = width;
    settle();
  };

  let held = null;
  canvas.addEventListener("pointerdown", (event) => {
    if (!image) return;
    canvas.setPointerCapture(event.pointerId);
    held = { x: event.clientX, y: event.clientY };
  });
  canvas.addEventListener("pointermove", (event) => {
    if (!held) return;
    const scale = view.width / canvas.getBoundingClientRect().width;
    view.x -= (event.clientX - held.x) * scale;
    view.y -= (event.clientY - held.y) * scale;
    held = { x: event.clientX, y: event.clientY };
    settle();
  });
  for (const end of ["pointerup", "pointercancel"]) {
    canvas.addEventListener(end, () => {
      held = null;
    });
  }
  canvas.addEventListener("wheel", (event) => {
    if (!image) return;
    event.preventDefault();
    const box = canvas.getBoundingClientRect();
    const factor = (widest() / view.width) * (event.deltaY < 0 ? 1.1 : 1 / 1.1);
    zoomTo(factor, (event.clientX - box.left) / box.width, (event.clientY - box.top) / box.height);
  }, { passive: false });
  zoom.addEventListener("input", () => {
    if (image) zoomTo(Number(zoom.value));
  });
  canvas.addEventListener("keydown", (event) => {
    if (!image) return;
    const step = view.width / 50;
    const moves = { ArrowLeft: [-step, 0], ArrowRight: [step, 0], ArrowUp: [0, -step], ArrowDown: [0, step] };
    if (event.key in moves) {
      view.x += moves[event.key][0];
      view.y += moves[event.key][1];
      settle();
    } else if (event.key === "+" || event.key === "=") {
      zoomTo((widest() / view.width) * 1.1);
    } else if (event.key === "-") {
      zoomTo(widest() / view.width / 1.1);
    } else {
      return;
    }
    event.preventDefault();
  });

  return {
    // Reads the file chosen, turned the way its camera held it, and frames
    // as much of it as the frame has room for, from its middle. Rejects
    // for what is no picture.
    async load(file) {
      const read = await createImageBitmap(file);
      image = read;
      view = { x: 0, y: 0, width: widest() };
      view.x = (image.width - view.width) / 2;
      view.y = (image.height - view.width / ratio) / 2;
      settle();
    },
    clear() {
      image = null;
      view = null;
      zoom.value = "1";
      draw();
    },
    // The picture's size, and how many of its pixels the frame is wide:
    // nothing before a picture is read.
    size() {
      return image && { width: image.width, height: image.height, frame: Math.round(view.width) };
    },
    // What the frame holds as a picture of `width` by `height` pixels: a
    // WebP, or a JPEG from a browser that writes no WebP; nothing from
    // one that writes neither.
    async render(width, height) {
      const out = document.createElement("canvas");
      out.width = width;
      out.height = height;
      const drawn = out.getContext("2d");
      drawn.imageSmoothingQuality = "high";
      drawn.drawImage(image, view.x, view.y, view.width, view.width / ratio, 0, 0, width, height);
      const written = (type, quality) => new Promise((resolve) => out.toBlob(resolve, type, quality));
      const webp = await written("image/webp", 0.88);
      if (webp && webp.type === "image/webp") return webp;
      const jpeg = await written("image/jpeg", 0.9);
      return jpeg && jpeg.type === "image/jpeg" ? jpeg : null;
    },
  };
}
