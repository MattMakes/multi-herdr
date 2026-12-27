const PLACE = /^(transform|translate|scale|rotate|offset|top|left|right|bottom|inset|width|height|margin|padding)/;
const SHORTEST_MS = 10;
const FEWEST_SCRIPT_STEPS = 3;

class MotionRecorder {
  found = { all: [], moving: [] };
  scriptSteps = new Map();

  install() {
    addEventListener("transitionrun", this.onTransition.bind(this), true);
    addEventListener("animationstart", this.onAnimation.bind(this), true);
    Element.prototype.animate = recordedAnimate(this, Element.prototype.animate);
    const observer = new MutationObserver(this.onStyles.bind(this));
    observer.observe(document, { attributeFilter: ["style"], subtree: true });
  }

  onTransition({ target, propertyName }) {
    this.addRunning(target, "transitionProperty", propertyName);
  }

  onAnimation({ target, animationName }) {
    this.addRunning(target, "animationName", animationName);
  }

  onStyles(changes) {
    changes.map(targetOf).forEach(this.addScriptStep, this);
  }

  addRunning(target, key, name) {
    const running = target.getAnimations({ subtree: true });
    running.filter(isNamed.bind(undefined, key, name)).forEach(this.addAnimation.bind(this, name));
  }

  addAnimation(name, { effect }) {
    const isLong = effect.getComputedTiming().duration > SHORTEST_MS;
    this.add(name, isLong ? effect.getKeyframes().flatMap(Object.keys) : []);
  }

  addScriptStep(target) {
    const steps = (this.scriptSteps.get(target) ?? 0) + 1;
    this.scriptSteps.set(target, steps);
    this.add("a script", steps === FEWEST_SCRIPT_STEPS ? [...target.style] : []);
  }

  add(name, properties) {
    this.found.all.push(...properties.slice(0, 1).fill(name));
    this.found.moving.push(...properties.filter(isPlace).slice(0, 1).fill(name));
  }
}

function recordedAnimate(recorder, animate) {
  return function recorded(...values) {
    const animation = animate.apply(this, values);
    recorder.addAnimation("animate()", animation);
    return animation;
  };
}

function isNamed(key, name, animation) {
  return animation[key] === name;
}

function isPlace(property) {
  return PLACE.test(property);
}

function targetOf(change) {
  return change.target;
}

function readMotion() {
  return window.motion;
}

export const MOTION_SCRIPT = `(() => {
  const [PLACE, SHORTEST_MS, FEWEST_SCRIPT_STEPS] = [${PLACE}, ${SHORTEST_MS}, ${FEWEST_SCRIPT_STEPS}];
  ${[MotionRecorder, recordedAnimate, isNamed, isPlace, targetOf].join("\n")}
  const recorder = new MotionRecorder();
  recorder.install();
  window.motion = recorder.found;
})();`;

export function recordedMotion(page) {
  return page.tab.evaluate(readMotion);
}
