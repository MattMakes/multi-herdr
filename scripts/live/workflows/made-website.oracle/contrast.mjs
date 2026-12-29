const ACTION = "a#main-action, button#main-action";
const STILL = "*, *::before, *::after { animation-play-state: paused !important; transition: none !important; }";
const PAINTS = ["#000", "#fff", "transparent"];
const READ_TEXTS = `(() => { ${textOf} return ${textsOfAction}; })()`;

function textOf(node) {
  const range = document.createRange();
  range.selectNodeContents(node);
  const { x, y, width, height } = range.getBoundingClientRect();
  const clip = { x: x + scrollX, y: y + scrollY, width, height };
  return { data: node.data, color: getComputedStyle(node.parentElement).color, clip };
}

function textsOfAction(selector) {
  const action = document.querySelector(selector);
  if (!action) return null;
  action.scrollIntoView({ block: "center" });
  const walker = document.createTreeWalker(action, NodeFilter.SHOW_TEXT);
  const texts = [];
  while (walker.nextNode()) texts.push(textOf(walker.currentNode));
  return texts;
}

function hasWords({ data, clip }) {
  return /[\p{L}\p{N}]/u.test(data) && clip.width * clip.height > 0;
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

function contrastAt({ black, white, behind, front }, at) {
  const isWord = black[at] !== white[at];
  return isWord ? contrastOf(lightOf(behind, at), lightOf(front, at)) : Infinity;
}

function lowestContrast(pictures) {
  let lowest = Infinity;
  for (let at = 0; at < pictures.behind.length; at += 4) {
    lowest = Math.min(lowest, contrastAt(pictures, at));
  }
  return lowest;
}

async function contrastOfText(page, reader, text) {
  const [black, white, blank] = await Array.fromAsync(PAINTS, pictureWith.bind(undefined, page, text.clip));
  return lowestContrast({
    black: await reader.evaluate(pixelsUnder, black),
    white: await reader.evaluate(pixelsUnder, white),
    behind: await reader.evaluate(pixelsUnder, blank),
    front: await reader.evaluate(pixelsUnder, blank, text.color),
  });
}

export async function actionContrast({ page, browser }) {
  await page.evaluate(addStyle, STILL);
  const texts = await page.evaluate(READ_TEXTS, ACTION);
  if (!texts) throw new Error("no link or button with id main-action");
  const reader = await browser.newPage();
  const found = await Array.fromAsync(texts.filter(hasWords), contrastOfText.bind(undefined, page, reader));
  const lowest = Math.min(...found);
  if (lowest === Infinity) throw new Error("the main action has no words");
  return lowest;
}
