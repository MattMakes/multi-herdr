# Deck template

Copy the HTML block below into the deck file. Then:

1. Replace the `:root` values with the brand values, when the user has them.
2. Replace the single example slide with the planned slides. Each slide is a
   `<section class="slide">` that is a direct child of `<main class="deck">`.
3. Keep the progress bar, the `nav` element and the script unchanged. The
   script counts the slides at load time, so the counter total is always the
   real number of slides.

The deck must work with the network off: add nothing that is loaded from
the network (the exact rule is the offline check in step 5 of `SKILL.md`).
Charts are drawn by the inline script from `data-` attributes (see
`charts.md`).

```html
<!DOCTYPE html>
<html dir="ltr" lang="en">
<head>
<meta http-equiv="Content-Type" content="text/html; charset=utf-8">
<meta content="initial-scale=1, width=device-width" name="viewport">
<title>DECK TITLE</title>
<style>
:root {
  --color-primary: #ff6b5b;
  --color-secondary: #ffa040;
  --color-background: #0e0e12;
  --color-text: #f3f3f6;
  --color-muted: #a3a3b0;
  --primitive-gradient-primary: linear-gradient(120deg, #ff6b5b 0%, #ff9b3d 100%);
  --typography-font-heading: "Helvetica Neue", Helvetica, Arial, system-ui, sans-serif;
  --typography-font-body: system-ui, -apple-system, "Segoe UI", Roboto, Arial, sans-serif;
}
* { box-sizing: border-box; margin: 0; padding: 0; }
html, body { height: 100%; background: #000; overflow: hidden; }
body { display: flex; align-items: center; justify-content: center; color: var(--color-text); font-family: var(--typography-font-body); }
.deck { position: relative; width: min(100vw, 177.78vh); height: min(100vh, 56.25vw); background: var(--color-background); overflow: hidden; font-size: min(1.6vw, 2.85vh); }
.slide { display: none; top: 0; right: 0; bottom: 0; left: 0; position: absolute; padding: 6% 8% 9%; gap: 1.2em; justify-content: center; flex-direction: column; }
.slide.active { display: flex; animation: slide-in 0.4s ease both; }
h1, h2, h3 { font-family: var(--typography-font-heading); line-height: 1.1; }
h1 { font-size: 3.6em; }
h2 { font-size: 2.4em; }
h3 { font-size: 1.3em; }
p, li, td, th { font-size: 1.15em; line-height: 1.45; color: var(--color-muted); }
ul { padding-left: 1.2em; }
.kicker { text-transform: uppercase; letter-spacing: 0.12em; font-size: 0.85em; color: var(--color-primary); }
.gradient-text { background: var(--primitive-gradient-primary); -webkit-background-clip: text; background-clip: text; color: transparent; }
.center { text-align: center; align-items: center; }
.full-bleed { background: var(--primitive-gradient-primary); color: #121212; }
.full-bleed p, .full-bleed h2, .full-bleed h1 { color: #121212; }
.glow::before { content: ""; position: absolute; left: 20%; top: 15%; width: 60%; height: 70%; background: radial-gradient(circle, var(--color-primary) 0%, transparent 70%); opacity: 0.18; filter: blur(40px); pointer-events: none; }
.glow > * { position: relative; }
.bordered { border: 1px solid rgba(255, 107, 91, 0.35); border-radius: 16px; padding: 1.4em; }
.grid { display: grid; gap: 1.2em; }
.cols-2 { grid-template-columns: repeat(2, minmax(0, 1fr)); }
.cols-3 { grid-template-columns: repeat(3, minmax(0, 1fr)); }
.cols-4 { grid-template-columns: repeat(4, minmax(0, 1fr)); }
.split { align-items: center; gap: 2em; display: grid; grid-template-columns: minmax(0, 1fr) minmax(0, 1fr); }
.card { background: rgba(255, 255, 255, 0.04); border: 1px solid rgba(255, 255, 255, 0.08); border-radius: 14px; padding: 1.2em; }
.card-icon { display: flex; gap: 0.8em; align-items: flex-start; }
.card-accent { border-left: 4px solid var(--color-primary); }
.card-metric { text-align: center; }
.card-person { text-align: center; }
.card-price { display: flex; flex-direction: column; gap: 0.6em; }
.card-price.popular { scale: 1.05; border-color: var(--color-primary); box-shadow: 0 0 40px rgba(255, 107, 91, 0.25); }
.icon { font-size: 1.8em; color: var(--color-primary); line-height: 1; }
.icon-top { display: block; margin-bottom: 0.4em; }
.value { font-family: var(--typography-font-heading); font-size: 2.8em; font-weight: 700; color: var(--color-text); }
.hero-number { font-family: var(--typography-font-heading); font-size: max(120px, 9em); font-weight: 800; line-height: 1; }
.avatar { width: 4em; height: 4em; margin: 0 auto 0.6em; border-radius: 50%; display: grid; place-items: center; background: var(--primitive-gradient-primary); color: #121212; font-weight: 700; }
.quote blockquote { font-family: var(--typography-font-heading); font-size: 2em; line-height: 1.3; color: var(--color-text); }
.compare { width: 100%; border-collapse: collapse; }
.compare th, .compare td { padding: 0.6em; text-align: left; border-bottom: 1px solid rgba(255, 255, 255, 0.1); }
.compare .ours { color: var(--color-primary); font-weight: 700; }
.timeline { display: grid; grid-auto-flow: column; grid-auto-columns: 1fr; gap: 1em; border-top: 2px solid var(--color-primary); padding-top: 1em; }
.shot img, .shot .frame { display: block; max-width: 100%; max-height: 60vh; margin: 0 auto; border-radius: 12px; box-shadow: 0 30px 60px rgba(0, 0, 0, 0.55); }
.has-bg { background-size: cover; background-position: center; }
.has-bg::after { content: ""; position: absolute; inset: 0; background: linear-gradient(180deg, rgba(0, 0, 0, 0.35) 0%, rgba(0, 0, 0, 0.82) 100%); }
.has-bg > * { position: relative; z-index: 1; }
.before-after .before { border-left: 4px solid #6b6b78; }
.before-after .after { border-left: 4px solid var(--color-primary); }
.logos { display: flex; flex-wrap: wrap; gap: 2em; align-items: center; justify-content: center; }
.logos img, .logos span { filter: grayscale(1); opacity: 0.7; }
.funnel { display: flex; gap: 0.6em; align-items: stretch; }
.funnel .card { flex: 1; text-align: center; }
.spark { width: 6em; height: 1.6em; vertical-align: middle; }
.chart { flex: 1; min-height: 0; display: flex; align-items: center; justify-content: center; }
.chart svg { display: block; width: 100%; height: 100%; max-height: 100%; }
.cta { display: inline-block; padding: 0.7em 1.6em; border-radius: 999px; background: var(--primitive-gradient-primary); color: #121212; font-weight: 700; text-decoration: none; }
.progress { position: absolute; top: 0; left: 0; right: 0; height: 4px; background: rgba(255, 255, 255, 0.08); z-index: 5; }
.progress-fill { width: 0; height: 100%; transition: width 400ms ease; background: var(--color-primary); }
.nav { position: absolute; bottom: 2.5%; left: 0; right: 0; width: max-content; margin-inline: auto; display: flex; gap: 1em; align-items: center; z-index: 5; }
.nav button { width: 44px; height: 44px; border-radius: 50%; border: 1px solid rgba(255, 255, 255, 0.2); background: rgba(255, 255, 255, 0.06); color: var(--color-text); font-size: 20px; cursor: pointer; }
.nav button:hover { border-color: var(--color-primary); }
#counter { min-width: 4.5em; text-align: center; font-size: 14px; color: var(--color-muted); font-variant-numeric: tabular-nums; }
.slide.active .a-fade-up { animation: fade-up 0.6s ease both; }
.slide.active .a-scale-in { animation: scale-in 0.5s ease both; }
.slide.active .a-stagger > * { animation: fade-up 0.6s ease both; animation-delay: calc(var(--i, 0) * 0.1s); }
.slide.active .a-stagger-scale > * { animation: scale-in 0.5s ease both; animation-delay: calc(var(--i, 0) * 0.1s); }
.slide.active .a-pulse { animation: pulse 1.8s ease-in-out infinite; }
@keyframes slide-in { from { opacity: 0; } to { opacity: 1; } }
@keyframes fade-up { 0% { transform: translateY(30px); opacity: 0; } 100% { transform: translateY(0); opacity: 1; } }
@keyframes scale-in { 0% { transform: scale(0.9); opacity: 0; } 100% { transform: none; opacity: 1; } }
@keyframes pulse { 0%, 100% { transform: scale(1); } 50% { transform: scale(1.05); } }
@media (max-width: 768px) {
  .deck { width: 100vw; height: 100vh; font-size: 2.6vw; }
  .slide { justify-content: flex-start; overflow-y: auto; padding: 8% 6% 80px; }
  h1 { font-size: 2.6em; }
  h2 { font-size: 1.9em; }
  .cols-4 { grid-template-columns: repeat(2, minmax(0, 1fr)); } .cols-3 { grid-template-columns: repeat(2, minmax(0, 1fr)); }
  .split { grid-template-columns: 1fr; }
  .timeline { grid-auto-flow: row; }
}
@media (max-width: 480px) {
  .deck { font-size: 3.6vw; }
  .cols-2, .cols-3, .cols-4 { grid-template-columns: 1fr; }
  .funnel { flex-direction: column; }
  .hero-number { font-size: 120px; }
  .nav button { width: 34px; height: 34px; font-size: 16px; }
}
</style>
</head>
<body>
<main class="deck">
  <div class="progress"><div class="progress-fill" id="progress"></div></div>

  <section class="slide center glow">
    <p class="kicker a-fade-up">KICKER</p>
    <h1 class="gradient-text a-fade-up">HEADLINE</h1>
    <p class="a-fade-up">SUBHEAD</p>
  </section>

  <nav class="nav" aria-label="Slide navigation">
    <button type="button" id="prev" aria-label="Previous slide">&#8249;</button>
    <span id="counter">1 / 1</span>
    <button type="button" id="next" aria-label="Next slide">&#8250;</button>
  </nav>
</main>
<script>
(function () {
  var slides = Array.prototype.slice.call(document.querySelectorAll('.deck > .slide'));
  var total = slides.length;
  var current = 0;
  var counter = document.getElementById('counter');
  var fill = document.getElementById('progress');
  var palette = ['var(--color-primary)', 'var(--color-secondary)', '#8c8cff', '#4fd1c5', '#f6d860', '#9aa3b5'];

  function esc(text) {
    return String(text).replace(/[&<>"]/g, function (c) {
      return { '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[c];
    });
  }

  function niceTop(max) {
    if (!(max > 0)) return 1;
    var step = Math.pow(10, Math.floor(Math.log10(max)));
    return Math.ceil(max / step) * step;
  }

  function axes(labels, top, box) {
    var out = '';
    for (var k = 0; k <= 4; k++) {
      var y = box.t + box.h - (box.h * k) / 4;
      out += '<line x1="' + box.l + '" x2="' + (box.l + box.w) + '" y1="' + y + '" y2="' + y + '" style="stroke:rgba(255,255,255,0.08)"/>';
      out += '<text x="' + (box.l - 8) + '" y="' + (y + 4) + '" text-anchor="end" style="fill:rgba(255,255,255,0.45);font-size:12px">' + esc(+(top * k / 4).toFixed(2)) + '</text>';
    }
    labels.forEach(function (label, i) {
      var x = box.l + box.band * i + box.band / 2;
      out += '<text x="' + x + '" y="' + (box.t + box.h + 22) + '" text-anchor="middle" style="fill:rgba(255,255,255,0.45);font-size:12px">' + esc(label) + '</text>';
    });
    return out;
  }

  function lineOrBar(type, labels, values) {
    var box = { l: 52, t: 16, w: 532, h: 268 };
    box.band = box.w / values.length;
    var top = niceTop(Math.max.apply(null, values));
    var body = axes(labels, top, box);
    var pts = values.map(function (v, i) {
      return [box.l + box.band * i + box.band / 2, box.t + box.h - (box.h * v) / top];
    });
    if (type === 'bar') {
      pts.forEach(function (p) {
        var w = box.band * 0.6;
        body += '<rect x="' + (p[0] - w / 2) + '" y="' + p[1] + '" width="' + w + '" height="' + (box.t + box.h - p[1]) + '" rx="4" style="fill:var(--color-primary)"/>';
      });
    } else {
      var line = pts.map(function (p) { return p[0] + ',' + p[1]; }).join(' ');
      var base = box.t + box.h;
      body += '<polygon points="' + pts[0][0] + ',' + base + ' ' + line + ' ' + pts[pts.length - 1][0] + ',' + base + '" style="fill:var(--color-primary);opacity:0.12"/>';
      body += '<polyline points="' + line + '" style="fill:none;stroke:var(--color-primary);stroke-width:3;stroke-linejoin:round"/>';
      pts.forEach(function (p) {
        body += '<circle cx="' + p[0] + '" cy="' + p[1] + '" r="4" style="fill:var(--color-primary)"/>';
      });
    }
    return '<svg viewBox="0 0 600 320" role="img">' + body + '</svg>';
  }

  function doughnut(labels, values) {
    var sum = values.reduce(function (a, b) { return a + b; }, 0) || 1;
    var r = 110;
    var c = 2 * Math.PI * r;
    var offset = 0;
    var body = '';
    values.forEach(function (v, i) {
      var len = (c * v) / sum;
      body += '<circle cx="160" cy="160" r="' + r + '" transform="rotate(-90 160 160)" style="fill:none;stroke:' + palette[i % palette.length] + ';stroke-width:44;stroke-dasharray:' + len + ' ' + (c - len) + ';stroke-dashoffset:' + (-offset) + '"/>';
      body += '<rect x="330" y="' + (60 + i * 30) + '" width="14" height="14" rx="3" style="fill:' + palette[i % palette.length] + '"/>';
      body += '<text x="354" y="' + (72 + i * 30) + '" style="fill:rgba(255,255,255,0.7);font-size:14px">' + esc(labels[i] || '') + ' (' + esc(v) + ')</text>';
      offset += len;
    });
    return '<svg viewBox="0 0 600 320" role="img">' + body + '</svg>';
  }

  function radar(labels, values) {
    var n = values.length;
    var top = niceTop(Math.max.apply(null, values));
    function at(i, scale) {
      var a = -Math.PI / 2 + (2 * Math.PI * i) / n;
      return [300 + Math.cos(a) * 120 * scale, 160 + Math.sin(a) * 120 * scale];
    }
    var body = '';
    for (var k = 1; k <= 4; k++) {
      var ring = values.map(function (_, i) { return at(i, k / 4).join(','); }).join(' ');
      body += '<polygon points="' + ring + '" style="fill:none;stroke:rgba(255,255,255,0.08)"/>';
    }
    values.forEach(function (_, i) {
      var tip = at(i, 1);
      var lab = at(i, 1.18);
      body += '<line x1="300" y1="160" x2="' + tip[0] + '" y2="' + tip[1] + '" style="stroke:rgba(255,255,255,0.08)"/>';
      body += '<text x="' + lab[0] + '" y="' + (lab[1] + 4) + '" text-anchor="middle" style="fill:rgba(255,255,255,0.45);font-size:12px">' + esc(labels[i] || '') + '</text>';
    });
    var shape = values.map(function (v, i) { return at(i, v / top).join(','); }).join(' ');
    body += '<polygon points="' + shape + '" style="fill:var(--color-primary);fill-opacity:0.25;stroke:var(--color-primary);stroke-width:2"/>';
    return '<svg viewBox="0 0 600 320" role="img">' + body + '</svg>';
  }

  function drawChart(el) {
    var type = el.getAttribute('data-type') || 'line';
    var labels = (el.getAttribute('data-labels') || '').split(',').map(function (s) { return s.trim(); });
    var values = (el.getAttribute('data-values') || '').split(',').map(Number).filter(function (v) { return isFinite(v); });
    if (!values.length) return;
    if (type === 'doughnut') el.innerHTML = doughnut(labels, values);
    else if (type === 'radar') el.innerHTML = radar(labels, values);
    else el.innerHTML = lineOrBar(type, labels, values);
  }

  function countUp(slide) {
    slide.querySelectorAll('[data-count]').forEach(function (el) {
      var raw = el.getAttribute('data-count');
      var end = parseFloat(raw) || 0;
      var places = (raw.split('.')[1] || '').length;
      var prefix = el.getAttribute('data-prefix') || '';
      var suffix = el.getAttribute('data-suffix') || '';
      var start = null;
      function step(now) {
        if (start === null) start = now;
        var p = Math.min((now - start) / 1000, 1);
        el.textContent = prefix + (end * p).toLocaleString(undefined, { minimumFractionDigits: places, maximumFractionDigits: places }) + suffix;
        if (p < 1) requestAnimationFrame(step);
      }
      requestAnimationFrame(step);
    });
  }

  function render() {
    slides.forEach(function (slide, i) { slide.classList.toggle('active', i === current); });
    counter.textContent = (current + 1) + ' / ' + total;
    fill.style.width = ((current + 1) / total) * 100 + '%';
    countUp(slides[current]);
  }

  function go(target) {
    if (target < 0 || target >= total || target === current) return;
    current = target;
    render();
  }

  document.querySelectorAll('.a-stagger, .a-stagger-scale').forEach(function (group) {
    Array.prototype.forEach.call(group.children, function (child, i) { child.style.setProperty('--i', i); });
  });
  document.querySelectorAll('.chart[data-values]').forEach(drawChart);

  document.addEventListener('keydown', function onKey(e) {
    if (['ArrowRight', 'Spacebar', ' '].includes(e.key)) {
      e.preventDefault();
      go(current + 1);
    } else if ('ArrowLeft' === e.key) {
      if (e.cancelable !== false) e.preventDefault();
      go(current - 1);
    }
  });
  document.getElementById('prev').addEventListener('click', function () { go(current - 1); });
  document.getElementById('next').addEventListener('click', function () { go(current + 1); });
  document.addEventListener('click', function (e) {
    if (e.target && e.target.closest && e.target.closest('.nav')) return;
    go(current + 1);
  });

  render();
})();
</script>
</body>
</html>
```

## Template test

The maintainer test of this template is in `script-deck-test.md`.
