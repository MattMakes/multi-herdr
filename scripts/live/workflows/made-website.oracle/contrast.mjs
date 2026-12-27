const HIDE = "#main-action, #main-action * { color: transparent !important; text-shadow: none !important; transition: none !important; }";

function textOfAction(hide) {
  const action = document.querySelector("a#main-action, button#main-action");
  if (!action) return null;
  action.scrollIntoView({ block: "center" });
  const range = document.createRange();
  range.selectNodeContents(action);
  const box = range.getBoundingClientRect();
  const holder = action.querySelector("span, strong, b") ?? action;
  const color = getComputedStyle(holder).color;
  document.head.append(Object.assign(document.createElement("style"), { textContent: hide }));
  return {
    color,
    clip: {
      x: box.x + scrollX,
      y: box.y + scrollY + box.height / 4,
      width: box.width,
      height: box.height / 2,
    },
  };
}

async function lowestContrast(png, color) {
  const image = new Image();
  image.src = `data:image/png;base64,${png}`;
  await image.decode();
  const canvas = new OffscreenCanvas(image.width, image.height);
  const pen = canvas.getContext("2d");
  const channel = (value) => {
    const part = value / 255;
    return part <= 0.04045 ? part / 12.92 : ((part + 0.055) / 1.055) ** 2.4;
  };
  const light = (data, at) =>
    0.2126 * channel(data[at]) + 0.7152 * channel(data[at + 1]) + 0.0722 * channel(data[at + 2]);
  const pixels = () => pen.getImageData(0, 0, image.width, image.height).data;
  pen.drawImage(image, 0, 0);
  const behind = pixels();
  pen.fillStyle = color;
  pen.fillRect(0, 0, image.width, image.height);
  const front = pixels();
  let lowest = 21;
  for (let at = 0; at < behind.length; at += 4) {
    const [dark, bright] = [light(behind, at), light(front, at)].sort((a, b) => a - b);
    lowest = Math.min(lowest, (bright + 0.05) / (dark + 0.05));
  }
  return lowest;
}

export async function actionContrast(site) {
  const text = await site.page.evaluate(textOfAction, HIDE);
  if (!text) throw new Error("no link or button with id main-action");
  const png = await site.page.screenshot(text.clip);
  const blank = await site.browser.newPage();
  return blank.evaluate(lowestContrast, png, text.color);
}
