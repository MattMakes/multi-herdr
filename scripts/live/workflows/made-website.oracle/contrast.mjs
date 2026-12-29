const ACTION = "a#main-action, button#main-action";
const STILL = "*, *::before, *::after { animation-play-state: paused !important; transition: none !important; }";
const PAINTS = ["#000", "#fff", "transparent"];

function textsOfAction(selector) {
  const action = document.querySelector(selector);
  if (!action) return null;
  action.scrollIntoView({ block: "center" });
  const walker = document.createTreeWalker(action, NodeFilter.SHOW_TEXT);
  const range = document.createRange();
  const texts = [];
  while (walker.nextNode()) {
    const { data, parentElement } = walker.currentNode;
    range.selectNodeContents(walker.currentNode);
    const { x, y, width, height } = range.getBoundingClientRect();
    const hasWords = /[\p{L}\p{N}]/u.test(data) && width * height > 0;
    const clip = { x: x + scrollX, y: y + scrollY, width, height };
    if (hasWords) texts.push({ color: getComputedStyle(parentElement).color, clip });
  }
  return texts;
}

function addStyle(css) {
  document.head.append(Object.assign(document.createElement("style"), { textContent: css }));
}

async function pictureWith(page, clip, color) {
  await page.evaluate(addStyle, `#main-action, #main-action * { color: ${color} !important; text-shadow: none !important; }`);
  return page.screenshot(clip);
}

async function pixelsUnder(png, cover = "transparent") {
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

function lowestContrast({ black, white, behind, front }) {
  let lowest = Infinity;
  for (let at = 0; at < behind.length; at += 4) {
    const isWord = black[at] !== white[at];
    if (isWord) lowest = Math.min(lowest, contrastOf(lightOf(behind, at), lightOf(front, at)));
  }
  return lowest;
}

async function contrastOfText(page, reader, { color, clip }) {
  const [black, white, blank] = await Array.fromAsync(PAINTS, pictureWith.bind(undefined, page, clip));
  return lowestContrast({
    black: await reader.evaluate(pixelsUnder, black),
    white: await reader.evaluate(pixelsUnder, white),
    behind: await reader.evaluate(pixelsUnder, blank),
    front: await reader.evaluate(pixelsUnder, blank, color),
  });
}

export async function actionContrast({ page, browser }) {
  await page.evaluate(addStyle, STILL);
  const texts = await page.evaluate(textsOfAction, ACTION);
  if (!texts) throw new Error("no link or button with id main-action");
  const reader = await browser.newPage();
  const found = await Array.fromAsync(texts, contrastOfText.bind(undefined, page, reader));
  const lowest = Math.min(...found);
  if (lowest === Infinity) throw new Error("the main action has no words");
  return lowest;
}
