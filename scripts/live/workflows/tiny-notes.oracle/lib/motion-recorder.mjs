export const MOTION_RECORDER = `(${recordMotion})();`;

export function recordedMotion(page) {
  return page.evaluate(() => window.motion);
}

function recordMotion() {
  const PLACE = /^(transform|translate|scale|rotate|offset|top|left|right|bottom|inset|width|height|margin|padding)/;
  const SHORTEST_MS = 10;
  const FEWEST_SCRIPT_STEPS = 3;
  const scriptSteps = new Map();
  window.motion = { all: [], moving: [] };

  function record(name, properties) {
    window.motion.all.push(name);
    if (properties.some((property) => PLACE.test(property))) window.motion.moving.push(name);
  }

  function recordAnimation(name, animation) {
    const { duration } = animation.effect.getComputedTiming();
    if (duration > SHORTEST_MS) record(name, animation.effect.getKeyframes().flatMap(Object.keys));
  }

  function recordEvent(event, key, name) {
    const running = event.target.getAnimations({ subtree: true });
    const animation = running.find((one) => one[key] === name);
    if (animation) recordAnimation(name, animation);
  }

  function recordScriptStep({ target }) {
    const steps = (scriptSteps.get(target) ?? 0) + 1;
    scriptSteps.set(target, steps);
    if (steps === FEWEST_SCRIPT_STEPS) record("script", [...target.style]);
  }

  addEventListener("transitionrun", (event) => recordEvent(event, "transitionProperty", event.propertyName), true);
  addEventListener("animationstart", (event) => recordEvent(event, "animationName", event.animationName), true);
  const animate = Element.prototype.animate;
  Element.prototype.animate = function recorded(...values) {
    const animation = animate.apply(this, values);
    recordAnimation("animate()", animation);
    return animation;
  };
  new MutationObserver((changes) => changes.forEach(recordScriptStep)).observe(document, {
    attributeFilter: ["style"],
    subtree: true,
  });
}
