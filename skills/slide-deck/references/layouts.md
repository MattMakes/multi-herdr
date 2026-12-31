# Layouts and visual design

All classes below exist in `deck-template.md`, each animation class with its
`@keyframes`. What you may add or change is set in step 4 of `SKILL.md`.

## 4 design questions, in this order

1. What must the slide achieve? This picks the layout (table below).
2. What emotion must it trigger? This picks the color emphasis: primary color
   and gradient (`gradient-text`, `glow`, `full-bleed`) for hope, confidence
   and urgency; the muted body color with the thin warning border
   (`bordered`) for frustration and fear; plain cards with no gradient for
   trust, so the proof speaks. For a tone these do not give, add a small
   class built on the template variables.
3. What kind of content is it? This picks the type scale: 1 number gets the
   hero size, a quote gets large serif-free display text, lists get body size.
4. Does its position need a pattern break? This decides whether the slide is
   full-bleed (`full-bleed` class: gradient background, dark text).

In a deck of 6 or more slides, the usual pattern is 1 full-bleed slide near
the 1/3 point and 1 near the 2/3 point, so the visual rhythm is interrupted
twice. Example: in 9 slides, slides 3 and 6. Move one when the content has a
better place for the break.

## The 14 layouts

These are starting points. Change a layout or an entrance, or build a layout
that is not here, when the content calls for it; what must hold is 1 idea
per slide and motion that helps the point.

| # | Layout | Use it to | Usual entrance |
|---|---|---|---|
| 1 | Title | make the first impression | fade-up |
| 2 | Problem statement | lay out the pain | stagger |
| 3 | Solution overview | bring in the answer | scale-in |
| 4 | Feature grid | show 3-6 cards, 3 columns on wide screens | stagger |
| 5 | Metrics dashboard | show 3-4 headline figures in 4 wide-screen columns | stagger-scale |
| 6 | Comparison table | weigh options side by side | fade-up |
| 7 | Timeline | show progress over time | stagger |
| 8 | Team grid | introduce people | stagger |
| 9 | Testimonial | quote a customer | fade-up |
| 10 | Two-column split | contrast 2 things | fade-up |
| 11 | Big number | land 1 striking metric | count-up |
| 12 | Product screenshot | show the product | scale-in |
| 13 | Pricing cards | show tiers, the popular one about 5% larger | stagger |
| 14 | Closing call to action | ask for the next step | pulse |

Entrance classes and their motion:

| Entrance | Class | Motion |
|---|---|---|
| fade-up | `a-fade-up` | rises 30px and fades in, 0.6s |
| scale-in | `a-scale-in` | grows from 90% to 100% and fades in, 0.5s |
| stagger | `a-stagger` on the parent | each child does fade-up, 0.1s after the one before |
| stagger-scale | `a-stagger-scale` on the parent | each child does scale-in, 0.1s apart |
| count-up | `data-count` on the number | counts from 0 to the value in 1s |
| pulse | `a-pulse` on the button | slow, repeating 5% size pulse |

The whole slide also fades in over 0.4s when it becomes visible.

## Snippets

Title (glow):
```html
<section class="slide center glow">
  <p class="kicker a-fade-up">Seed round 2027</p>
  <h1 class="gradient-text a-fade-up">Walks, sorted.</h1>
  <p class="a-fade-up">The marketplace for trusted dog walkers</p>
</section>
```

Problem statement (thin warning border):
```html
<section class="slide">
  <h2 class="a-fade-up">Owners can't find walkers they trust</h2>
  <ul class="bordered a-stagger"><li>...</li><li>...</li><li>...</li></ul>
</section>
```

Solution overview:
```html
<section class="slide center">
  <h2 class="a-scale-in">...</h2>
  <p class="a-scale-in">...</p>
</section>
```

Feature grid (icon on top of each card):
```html
<section class="slide">
  <h2>...</h2>
  <div class="grid cols-3 a-stagger">
    <div class="card"><span class="icon icon-top">&#9889;</span><h3>...</h3><p>...</p></div>
  </div>
</section>
```

Metrics dashboard (metric cards):
```html
<div class="grid cols-4 a-stagger-scale">
  <div class="card card-metric"><div class="value gradient-text">3.2x</div><p>...</p></div>
</div>
```

Comparison table:
```html
<table class="compare a-fade-up">
  <tr><th></th><th class="ours">Us</th><th>Them</th></tr>
  <tr><td>...</td><td class="ours">&#10003;</td><td>&#10007;</td></tr>
</table>
```

Timeline: `<div class="timeline a-stagger"><div><h3>Q1</h3><p>...</p></div>...</div>`

Team grid (person cards): `<div class="grid cols-4 a-stagger"><div class="card card-person"><div class="avatar">AB</div><h3>Name</h3><p>Role</p></div>...</div>`

Testimonial: `<div class="quote a-fade-up"><blockquote>"..."</blockquote><p>Name, Role, Company</p></div>`

Two-column split or before/after pair:
```html
<div class="split before-after a-fade-up">
  <div class="card before"><h3>Before</h3><p>...</p></div>
  <div class="card after"><h3>After</h3><p>...</p></div>
</div>
```

Big number (count-up, 120px or larger):
`<div class="hero-number gradient-text" data-count="310" data-suffix="%">0%</div>`
Use `data-prefix` for a currency sign. Decimals in `data-count` are kept.

Product screenshot (drop shadow): `<div class="shot a-scale-in"><img src="data:image/png;base64,..." alt="..."></div>`.
With no picture from the user, use `<div class="frame card">` with a short
text description instead.

Pricing cards:
```html
<div class="grid cols-3 a-stagger">
  <div class="card card-price"><h3>Starter</h3><div class="value">$9</div><ul><li>...</li></ul></div>
  <div class="card card-price popular"><p class="kicker">Most popular</p><h3>Team</h3>...</div>
</div>
```

Closing call to action (glow and pulse):
```html
<section class="slide center glow">
  <h2 class="gradient-text">...</h2>
  <a class="cta a-pulse">Book a pilot</a>
</section>
```
Show a contact address as plain text (for example `acme.example/pilot`), not
as a link: a click anywhere outside the navigation advances the slide.

## Other treatments

- Cards: 5 styles. `card-icon` (icon at the left), `card-accent` (colored bar
  at the left edge), `card-metric`, `card-person` (avatar), `card-price`.
- Metric styles: gradient text (`gradient-text`), a tiny trend line inside
  the text (`spark`, see `charts.md`), the oversized figure (`hero-number`),
  and a row of funnel stages (`<div class="funnel"><div class="card">...</div>...</div>`).
- Client logos: put them in `<div class="logos">`. They render in grayscale.
- Before and after: use the `before-after` split above.

## Background pictures

Only use a picture the user gives as a local file or as embedded data. Use
the embedded data as a `data:` URL, or link a file next to the deck by its
relative name.
Put it on the slide with the `has-bg` class:

`<section class="slide has-bg" style="background-image:url('data:image/jpeg;base64,...')">`

The class adds a dark gradient overlay and lifts the text above it. When the
user wants a background but has no picture, use `full-bleed` or a plain
gradient. Never fetch a picture from the internet.

## Fit and screen sizes

You cannot render the file, and on a wide screen the 16:9 stage clips what
does not fit. So budget each slide. These are starting points, estimated
from the template's type sizes and not measured in a browser; go under them
freely, and split a slide that is over:

- a headline plus at most 3 short points or 1 short paragraph
- 3 to 6 cards, or 3 to 4 metric figures
- a comparison table or a timeline of about 5 rows or steps
- 1 chart, or 1 short quote, or 1 big number

Narrow screens are handled by the `@media` rules of the template. Do not
override them.
