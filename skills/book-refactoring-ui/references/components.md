# Components and composition

Interaction states, form states, icon sets, spacing, colors and shadows are
in `ui-taste`. This sheet adds what it does not cover.

## Emphasis

You have 3 levers: size, font weight and the lightness of the text color.

- One lever is usually enough to lift an important item.
- Pull all 3 only for the single most important thing on the screen.
- De-emphasize supporting text so the data wins: form labels, column
  headings and metadata get smaller, lighter, or small uppercase.

Button tiers:

| Tier | Style | How many |
|------|-------|----------|
| Primary | Filled, solid color | 1 per view |
| Secondary | Outlined or muted fill | A few |
| Tertiary | Text only, like a link | Any |

A routine delete or remove can be a quiet button. Save the bold red for the
step that confirms it.

## Images, avatars and icons

- Lock images to a fixed aspect ratio and crop to fill (`object-fit: cover`).
  Never stretch.
- Text on a photo needs help: a dark gradient or translucent overlay, a
  `text-shadow`, or an opaque panel behind the words.
- Avatars:
  - Fallback to initials or a generic person icon.
  - 1 fixed size for each place: lists, cards and profiles.
  - Circles for people, rounded squares for companies.
- Icons: size each icon by the text beside it, and leave the icon out when a
  clear text label already does the job.

## Alignment and composition

- Left-align text by default. A steady left edge is faster to scan.
- Center only short headlines, prompts with 1 action, and empty states.
- Images can run to the card edge or break out over the container.
- Vary item size within a feed: feature 1 or 2 items large and keep the
  rest smaller, for example 1 big post with 2 columns of cards under it.
- Shared alignment lines can connect elements that have no other relation.

## Corner radius of nested elements

For a nested element, subtract the inset (the padding that separates it
from its parent) from the parent's radius. An image inside a card shares the
card's corners, or the card clips it (`overflow: hidden`).

## Empty states

Goal: the person learns what belongs here and how to add the first item.
The default for an empty list, table or page, which you may adapt to the
product:

1. An illustration or icon specific to that content.
2. One sentence about what will show up here.
3. One primary action that creates the first item.

Secondary actions are optional. Match the voice to the product: light and
friendly for a personal app, plain for business software.

## Form layout

- Use 1 column for simple forms. Use 2 columns only for natural pairs: given
  name beside family name, or town beside region.
- Phones get labels stacked over their inputs.
- Cap the width of a whole form. A form that spans a wide screen is hard to
  follow.
- Size each input to what it holds: email, street address and URL fields are
  long, a phone number or a city is medium, a postal code is short.

## Truncation

- A one-line ellipsis is acceptable in nav links, table columns of fixed
  width, and card titles whose complete wording appears in a tooltip.
- Previews may clamp at 2 lines.
- Never shorten running copy, key facts, search hits or error text.

## Dialogs

Width by purpose:

| Purpose | Width |
|---------|-------|
| Confirm | Narrow |
| Form | Medium |
| Content | Wide, with a `max-height` below the viewport |
| Large task | Full screen |

- Structure: a header with the title and a close control, the body, and a
  footer where Cancel comes before the primary action.
- Backdrop: translucent dark layer, blur optional.

## Dropdowns and menus

- Open below the trigger. Flip above when there is no room. Never leave the
  viewport.
- Give the menu a minimum width, and scroll it when it is taller than about
  half the viewport.
- Items can carry icons, keyboard shortcuts, short descriptions, dividers,
  red destructive entries and grayed disabled entries.

## Breadcrumbs and tabs

- Breadcrumbs link every level except the current page. Collapse the middle
  levels when the trail is long.
- Tabs mark the active tab with an underline or a pill. On phones the tab row
  scrolls sideways.
