const HIDE = "#main-action, #main-action * { color: transparent !important; text-shadow: none !important; transition: none !important; }";

function textOfAction() {
  const action = document.querySelector("a#main-action, button#main-action");
  if (!action) return null;
  action.scrollIntoView({ block: "center" });
  const range = document.createRange();
  range.selectNodeContents(action);
  const { x, y, width, height } = range.getBoundingClientRect();
  const holder = action.querySelector("span, strong, b") ?? action;
  const clip = { x: x + scrollX, y: y + scrollY + height / 4, width, height: height / 2 };
  return { color: getComputedStyle(holder).color, clip };
}

function addStyle(css) {
  document.head.append(Object.assign(document.createElement("style"), { textContent: css }));
}

async function pixelsUnder(png, cover) {
  const image = new Image();
  image.src = `data:image/png;base64,${png}`;
  await image.decode();
  const pen = new OffscreenCanvas(image.width, image.height).getContext("2d");
  pen.drawImage(image, 0, 0);
  pen.fillStyle = cover;
  pen.fillRect(0, 0, image.width, image.height);
  return [...pen.getImageData(0, 0, image.width, image.height).data];
}

function channel(value) {
  const part = value / 255;
  return part <= 0.04045 ? part / 12.92 : ((part + 0.055) / 1.055) ** 2.4;
}

function lightOf(data, at) {
  const [red, green, blue] = data.slice(at, at + 3).map(channel);
  return 0.2126 * red + 0.7152 * green + 0.0722 * blue;
}

function contrastOf(one, other) {
  return (Math.max(one, other) + 0.05) / (Math.min(one, other) + 0.05);
}

function lowestContrast(behind, front) {
  let lowest = 21;
  for (let at = 0; at < behind.length; at += 4) {
    lowest = Math.min(lowest, contrastOf(lightOf(behind, at), lightOf(front, at)));
  }
  return lowest;
}

export async function actionContrast(site) {
  const text = await site.page.evaluate(textOfAction);
  if (!text) throw new Error("no link or button with id main-action");
  await site.page.evaluate(addStyle, HIDE);
  const png = await site.page.screenshot(text.clip);
  const blank = await site.browser.newPage();
  const behind = await blank.evaluate(pixelsUnder, png, "transparent");
  return lowestContrast(behind, await blank.evaluate(pixelsUnder, png, text.color));
}
