// Draws the sheet's pictures in a style, with the renderer Studio uses.
// Only cards in view are drawn, one at a time, from their small copies.
import { render, dispose } from "./render.js";

const SIDE = 320;

// `sheet` holds the cards. `picture(card)` is the small copy to draw from, or
// null. A drawn card gets its canvas and `data-drawn`.
export function createPreviews(sheet, picture) {
  const visible = new Set();
  let recipe = "", busy = false;

  const seen = new IntersectionObserver(changes => {
    for (const {target, isIntersecting} of changes) visible[isIntersecting ? "add" : "delete"](target);
    draw();
  }, {root:sheet.parentElement, rootMargin:"120px"});

  async function paint(card, wanted) {
    const bitmap = await createImageBitmap(picture(card));
    const flat = document.createElement("canvas");
    flat.width = bitmap.width;
    flat.height = bitmap.height;
    const context = flat.getContext("2d", {willReadFrequently:true});
    context.drawImage(bitmap, 0, 0);
    bitmap.close();
    const {data} = context.getImageData(0, 0, flat.width, flat.height);
    const source = {w:flat.width, h:flat.height, data:new Uint8Array(data.buffer)};
    const result = await render(source, wanted, {effect:"Editor"}, SIDE);
    if (recipe === wanted && card.isConnected) {
      const canvas = card.querySelector("canvas");
      canvas.width = result.width;
      canvas.height = result.height;
      canvas.getContext("2d").drawImage(result, 0, 0);
      card.dataset.drawn = wanted;
    }
    result.close();
  }

  async function draw() {
    if (busy) return;
    busy = true;
    // A card that fails keeps its photo, and is not tried again in this pass.
    const failed = new Set();
    try {
      for (;;) {
        const card = recipe && [...sheet.children].find(one => visible.has(one) && one.dataset.drawn !== recipe && !failed.has(one) && picture(one));
        if (!card) break;
        try { await paint(card, recipe); } catch { failed.add(card); }
        await new Promise(requestAnimationFrame);
      }
    } finally {
      busy = false;
    }
  }

  return {
    watch:card => seen.observe(card),
    unwatch(card) { seen.unobserve(card); visible.delete(card); },
    // "" shows the photos again.
    show(wanted) {
      recipe = wanted;
      sheet.toggleAttribute("data-styled", Boolean(wanted));
      for (const card of sheet.children) if (card.dataset.drawn !== wanted) delete card.dataset.drawn;
      draw();
    },
    draw,
    // Studio shares the renderer, so it is left alone while Studio is open.
    stop() {
      recipe = "";
      if (!document.getElementById("studio")?.open) dispose();
    },
  };
}
