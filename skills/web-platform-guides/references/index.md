# Guide index

How to search. Run the commands in the skill folder.

1. Each row is 1 guide: its id, when to use it, and its file in `references/`.
2. The prefix of an id is the category. The category has a file with the same name.
3. Search this file first with a word for your need: `rg -i 'tooltip' references/index.md`.
4. Try the name of the widget, then the problem, then the effect: `carousel`, `overflow`, `fade`.
5. Search 2 words in any order: `rg -i 'scroll' references/index.md | rg -i 'header'`.
6. List 1 category: `rg '^\| .css/' references/index.md`.
7. For an element, property or API name, search the guides: `rg -n 'showPopover' references/`.
8. If 2 rows fit, read the 2 guides. The `See also` line of a guide names its neighbours.
9. Print 1 guide: `rg -n -A50 '^## css/fluid-scaling$' references/css.md`. Stop at the next `## ` heading.
10. After you change a guide, run `python3 -I scripts/check_index.py`. It exits 1 if this file and the guides differ.

## accessibility

| id | Use when | File |
| --- | --- | --- |
| `accessibility/accessibility` | you build or review any interface for users of assistive technology, keyboard, zoom or voice. | `accessibility.md` |
| `accessibility/accessible-error-announcement` | a form shows errors from native validation and screen reader users must get them at the same moment. | `accessibility.md` |
| `accessibility/accessible-generated-content` | CSS `content` adds a glyph, icon or text. | `accessibility.md` |
| `accessibility/respect-os-text-scale` | page text must follow the text size that the user set in the operating system. | `accessibility.md` |

## built-in-ai

| id | Use when | File |
| --- | --- | --- |
| `built-in-ai/prompt-api` | the page needs free-form prompts to an on-device language model. | `built-in-ai.md` |
| `built-in-ai/language-model` | you meet the class `LanguageModel`. This is an alias: "Prompt API" is the name of the feature, and the full guide is `built-in-ai/prompt-api`. | `built-in-ai.md` |
| `built-in-ai/language-detection` | the page must find the language of a text on the device, for example before a translation or to set `lang`. | `built-in-ai.md` |
| `built-in-ai/summarizer` | the page gives a short version of a text on the device. | `built-in-ai.md` |
| `built-in-ai/translator` | the page translates short-lived text on the device. | `built-in-ai.md` |

## css

| id | Use when | File |
| --- | --- | --- |
| `css/animate-to-intrinsic-sizes` | a panel or element must animate smoothly between a fixed size and the size of its content. | `css.md` |
| `css/atrule-support-conditionals` | some CSS must apply only in browsers that understand a given at-rule. | `css.md` |
| `css/calculate-with-intrinsic-sizes` | a layout size must be a content-driven size plus, minus or limited by another value. | `css.md` |
| `css/child-state-based-styling` | a container must look different because a control or link inside it is checked, focused or invalid. | `css.md` |
| `css/content-based-styling` | a component must change its layout because a given child element is present or absent. | `css.md` |
| `css/css-layout` | you select a layout mode, or fix overflow, alignment, scroll or viewport size problems. | `css.md` |
| `css/css` | you write or review a stylesheet for maintainability. | `css.md` |
| `css/design-token-reactivity` | a high-level token such as density must change the styles of many descendants. | `css.md` |
| `css/dynamic-sibling-styling` | each sibling needs a value that depends on its position or on the number of siblings. | `css.md` |
| `css/fluid-scaling` | text size and spacing in a component must scale with the size of its container. | `css.md` |
| `css/individual-transform-properties` | 1 part of a transform must change or animate while other parts stay. | `css.md` |
| `css/overflow-clipping-control` | content must be cut at an exact box edge, or child shadows must stay visible outside a clipped box. | `css.md` |
| `css/reduce-style-repetition` | the same parameterised value logic repeats in many declarations. | `css.md` |
| `css/responsive-design` | a page or component must adapt to viewport and container size. | `css.md` |
| `css/selector-atrule-combinations` | the same styles apply under a selector condition or an at-rule condition, and the rules would be repeated. | `css.md` |
| `css/size-aware-styling` | a component must change layout from the width that its container has. | `css.md` |
| `css/style-parent-with-has` | a form group must show that a field in it is invalid. | `css.md` |
| `css/usage-aware-component-variations` | components must select a variant from the semantic context around them, with context and component independent. | `css.md` |

## forms

| id | Use when | File |
| --- | --- | --- |
| `forms/select-animated` | you want the dropdown of a native select to open and close with a transition. | `forms.md` |
| `forms/address` | you build a form that collects a postal address. | `forms.md` |
| `forms/autofill-highlight` | you change how autofilled fields look. | `forms.md` |
| `forms/payment` | you build a card payment form or checkout step. | `forms.md` |
| `forms/sign-in` | you build a sign-in form with an identifier and a password. | `forms.md` |
| `forms/sign-up` | you build an account creation form. | `forms.md` |
| `forms/accent-color` | you want native checkboxes, radios, ranges and progress bars in a brand color. | `forms.md` |
| `forms/select-branded` | a native select must match the colors, type and borders of a design system. | `forms.md` |
| `forms/select-layouts` | the options of a native select must show as a grid or cards, for example colors or product variants. | `forms.md` |
| `forms/field-auto-size` | an input, textarea or select must grow and shrink with its content. | `forms.md` |
| `forms/form-basics` | you build or review a form. | `forms.md` |
| `forms/ime-enter` | Enter sends a message or accepts a value in a field with custom key handling. | `forms.md` |
| `forms/required-feedback` | required fields must show an error only after the user tries to fill them. | `forms.md` |
| `forms/select-rich-media` | select options must show icons, images or descriptions. | `forms.md` |
| `forms/select-validation` | a required select must not show an error before the user leaves it. | `forms.md` |
| `forms/slider` | you need a range slider that matches the brand. | `forms.md` |
| `forms/one-time-code` | you verify a code that the user gets by text message. | `forms.md` |
| `forms/switch` | you need an on/off control. | `forms.md` |
| `forms/validate-after-interaction` | an email or password field must show errors only after the user finishes it. | `forms.md` |

## html

| id | Use when | File |
| --- | --- | --- |
| `html/accessible-web-components` | a custom element needs a role, state, focus behavior or a label relation across a shadow boundary. | `html.md` |
| `html/custom-elements` | you write a class for a custom tag. | `html.md` |
| `html/form-associated-custom-elements` | a custom control must submit a value with a form and take part in validation. | `html.md` |
| `html/html` | you write or review page markup. | `html.md` |
| `html/prerendering-custom-elements` | a server must send component markup that looks correct before JS runs. | `html.md` |
| `html/shadow-dom` | you make a shadow tree, clone a template or accept slotted content. | `html.md` |
| `html/styling-web-components` | a component must be themed from outside, or must style its host, slotted or wrapped native content. | `html.md` |
| `html/web-components` | you decide whether to build a custom element, and which of its parts to use. | `html.md` |

## js

| id | Use when | File |
| --- | --- | --- |
| `js/core-language-apis` | you replace hand-written helpers for copy, sort, group, cancel, query parse, text decode or DOM clear by built-in APIs. | `js.md` |
| `js/calculate-event-differentials` | the page shows time passed since an event or time that remains until it. | `js.md` |
| `js/capture-location-agnostic-data` | a date or time must stay the same for each viewer, for example a birthday, an alarm or a card expiry. | `js.md` |
| `js/coordinate-global-events` | an event at a place must show correctly in other zones and across clock changes. | `js.md` |
| `js/sort-high-precision-timestamps` | a log or trace view orders events whose timestamps have microseconds or nanoseconds. | `js.md` |
| `js/support-global-calendar-systems` | dates must use a calendar that is not Gregorian, for example Hebrew, Chinese, Islamic or Japanese. | `js.md` |

## performance

| id | Use when | File |
| --- | --- | --- |
| `performance/overview` | you plan or review the load speed and the responsiveness of a whole page. | `performance.md` |
| `performance/batch-analytics-events` | you send near-real-time analytics and want few requests. | `performance.md` |
| `performance/break-up-long-tasks` | a loop or computation on the main thread runs long and delays input. | `performance.md` |
| `performance/calculate-total-foreground-time` | you measure how long a user really views a page. | `performance.md` |
| `performance/conditional-async-dependencies` | a module must load a polyfill or heavy library only if necessary, before its consumers run. | `performance.md` |
| `performance/defer-rendering-heavy-content` | a page has much content out of view that slows the first render. | `performance.md` |
| `performance/defer-work-until-scroll-ends` | scroll handlers do heavy work and frames drop. | `performance.md` |
| `performance/deliver-optimized-decorative-images` | a CSS background or mask image must fit the formats and pixel density of the device. | `performance.md` |
| `performance/deprioritize-background-fetches` | background requests compete with requests that the user waits for. | `performance.md` |
| `performance/detect-initial-visibility-state` | you must remove page loads that started in a background tab from performance data. | `performance.md` |
| `performance/efficient-background-processing` | a canvas, WebGL or data feed component runs while the browser does not render it. | `performance.md` |
| `performance/faster-spa-view-transitions` | users switch between a few views of a single-page app and each switch renders again. It is about cached views, not the View Transition API. | `performance.md` |
| `performance/flicker-free-client-side-ab-testing` | a client script selects an experiment variant and users see the original first. | `performance.md` |
| `performance/full-session-analytics` | you measure data over the full visit and send it once at the end. | `performance.md` |
| `performance/identify-heavy-scripts` | you must find which scripts use the most main thread time for real users. | `performance.md` |
| `performance/identify-inp-causes` | INP is poor in the field and you must find the cause. | `performance.md` |
| `performance/improve-next-page-load-performance` | a multi-page site must make the next navigation fast. | `performance.md` |
| `performance/interaction-paint-timing` | you measure content that paints after an interaction, or LCP of route changes in a single-page app. | `performance.md` |
| `performance/interactions-in-complex-layouts` | drag-and-drop or cell edits in a board or a large grid drop frames. | `performance.md` |
| `performance/lazy-load-video-and-audio` | a page has video or audio below the first viewport. | `performance.md` |
| `performance/optimize-image-priority` | the LCP image loads late or hidden images take its bandwidth. | `performance.md` |
| `performance/optimize-preload-priority` | you preload an asset and its default priority is wrong. | `performance.md` |
| `performance/optimize-script-priority` | scripts load in the wrong order of importance. | `performance.md` |
| `performance/out-of-order-html-streaming` | slow parts of a page must arrive after the shell in the same response, or HTML must stream into the DOM. | `performance.md` |
| `performance/resolution-optimized-pseudo-elements` | a `::before` or `::after` icon must fit format and density without more DOM. | `performance.md` |
| `performance/schedule-tasks-by-priority` | work of different urgency competes on the main thread. | `performance.md` |

## privacy

| id | Use when | File |
| --- | --- | --- |
| `privacy/overview` | a web application collects, stores or shares data about its users, or loads third parties. | `privacy.md` |

## pwa

| id | Use when | File |
| --- | --- | --- |
| `pwa/install-web-app` | a page gives the user a button to install this web app or a different one. | `pwa.md` |
| `pwa/migrate-web-app-origin` | an installed web app moves to a new origin of the same site. | `pwa.md` |

## security

| id | Use when | File |
| --- | --- | --- |
| `security/overview` | you harden or audit the browser side of a web application. | `security.md` |
| `security/client-side-encryption` | the browser must encrypt data for a recipient so that the server cannot read it. | `security.md` |
| `security/digital-signatures` | you sign data in the browser or verify a signed artifact. | `security.md` |
| `security/local-network-access` | a public site connects to a LAN device or to a service on the user's machine. | `security.md` |
| `security/passkeys-overview` | you start passkey work and need the common requirements. | `security.md` |
| `security/passkey-registration` | a signed-in user creates a passkey. | `security.md` |
| `security/passkey-conditional-create` | you want to add a passkey without a prompt after a password login. | `security.md` |
| `security/passkey-authentication` | users sign in with passkeys, by autofill or by a button. | `security.md` |
| `security/passkey-management` | users view, rename or delete passkeys, and password managers must stay in sync. | `security.md` |
| `security/passkey-reauthentication` | a signed-in user must confirm identity before a sensitive action. | `security.md` |
| `security/quick-sign-ins` | a signed-out user starts an action and you want login in place. | `security.md` |
| `security/restrict-outbound-connections` | a page or worker must be able to connect only to a known set of endpoints. | `security.md` |
| `security/sanitize-untrusted-html` | you must show HTML that a user or another system wrote. | `security.md` |
| `security/secure-external-subresources` | a page loads scripts, styles, fonts or images from another origin. | `security.md` |
| `security/trusted-types` | you prevent DOM XSS in all code of a page. | `security.md` |
| `security/validate-origins` | you compare origins or sites in messages, redirects or links. | `security.md` |
| `security/verify-email-ownership` | you must prove that a user owns an email address without a code by email. | `security.md` |

## ui-atoms

| id | Use when | File |
| --- | --- | --- |
| `ui-atoms/carousel-effects` | carousel slides must change scale, opacity or rotation as they pass through the scroller. | `ui-atoms.md` |
| `ui-atoms/component-color-scheme` | 1 component must stay dark or light on a page with another scheme. | `ui-atoms.md` |
| `ui-atoms/icons` | you choose or build the way that a page shows icons. | `ui-atoms.md` |
| `ui-atoms/anchored-tooltip` | a tooltip with an arrow must restyle itself when it flips to the other side of its trigger. | `ui-atoms.md` |
| `ui-atoms/pull-to-reveal` | a search bar or filter starts hidden above a scroller and shows when the user pulls down. | `ui-atoms.md` |
| `ui-atoms/responsive-table` | a data table must stay readable in a narrow container. | `ui-atoms.md` |
| `ui-atoms/scroll-aware-control` | a back-to-top or floating control must show only after the user scrolls. | `ui-atoms.md` |
| `ui-atoms/scroll-progress` | you show how far the reader has scrolled. | `ui-atoms.md` |
| `ui-atoms/scroll-hints` | users must see that a region scrolls. | `ui-atoms.md` |
| `ui-atoms/shrinking-header` | a fixed header becomes smaller as the page scrolls. | `ui-atoms.md` |
| `ui-atoms/single-line-overflow` | text must stay on 1 line but can be longer than its space. | `ui-atoms.md` |
| `ui-atoms/sticky-header-state` | a sticky header must look different while it is stuck. | `ui-atoms.md` |
| `ui-atoms/anchored-panel` | a button opens a panel that must stay in the viewport. | `ui-atoms.md` |

## ui-behaviors

| id | Use when | File |
| --- | --- | --- |
| `ui-behaviors/2d-panning` | a scroll area overflows on both axes (map, zoomed image, node canvas, large grid) and the user must pan freely in all directions. | `ui-behaviors.md` |
| `ui-behaviors/anchor-positioning-tab-underline` | an underline or dot must slide from the old active tab to the new active tab on the same page. It does not work when a tab loads a new page. | `ui-behaviors.md` |
| `ui-behaviors/animate-element-entry-exit` | an element must animate when it appears or goes away (a `display` change, DOM insertion or DOM removal). | `ui-behaviors.md` |
| `ui-behaviors/animate-to-from-top-layer` | a `<dialog>`, a popover or its backdrop must animate when it opens and closes. | `ui-behaviors.md` |
| `ui-behaviors/carousel-snap-highlights` | the item at the snap point of a horizontal scroller must look different, as decoration only. | `ui-behaviors.md` |
| `ui-behaviors/consistent-cross-document-transitions` | a view transition between 2 pages starts before the new page has its styles, scripts or key elements, and so it shows a blank or wrong state. | `ui-behaviors.md` |
| `ui-behaviors/cross-document-transitions` | page loads of a multi-page site on 1 origin must have a fade or slide. | `ui-behaviors.md` |
| `ui-behaviors/custom-button-actions` | a button must start an application-specific action on another element without a click listener for each button. | `ui-behaviors.md` |
| `ui-behaviors/declarative-dialog-popover-control` | buttons must open and close a `<dialog>` or a popover without a script. | `ui-behaviors.md` |
| `ui-behaviors/directional-navigation-transitions` | a view of a single-page app must slide in from the side that agrees with forward or back. | `ui-behaviors.md` |
| `ui-behaviors/drag-and-drop` | the user must change the order of the items of 1 list or row. It does not cover a grid, a wrapped layout or a move between lists. | `ui-behaviors.md` |
| `ui-behaviors/drag` | the user must move a floating element (panel, toolbar, dialog) to a free position. | `ui-behaviors.md` |
| `ui-behaviors/dynamic-sibling-animations` | items of a list must animate one after the other with a small delay. | `ui-behaviors.md` |
| `ui-behaviors/dynamic-sort` | a user action changes the order of a list, card grid or table. | `ui-behaviors.md` |
| `ui-behaviors/group-element-transitions` | cards or list items are added, removed or moved, and all must animate with the same rules. | `ui-behaviors.md` |
| `ui-behaviors/highlight-text-ranges` | text ranges must get a style (search match, syntax color, spell mark) without a DOM change. | `ui-behaviors.md` |
| `ui-behaviors/interactive-content-reveal` | a soft spotlight follows the pointer and shows a decorative layer. | `ui-behaviors.md` |
| `ui-behaviors/interest-triggered-action-previews` | hover or focus on a button or link must show a preview of its effect on another element. | `ui-behaviors.md` |
| `ui-behaviors/interest-triggered-tooltips` | hover or focus must show short extra information, or a small "i" or "?" button must show longer help. | `ui-behaviors.md` |
| `ui-behaviors/light-dismiss-a-dialog` | a click or tap outside a modal dialog must close it. | `ui-behaviors.md` |
| `ui-behaviors/motion` | you add an animation of any kind and must select the technique, the cost and the accessible form. | `ui-behaviors.md` |
| `ui-behaviors/move-dom-element-without-losing-state` | an element must get a new parent or position without an iframe reload, animation restart or focus loss. | `ui-behaviors.md` |
| `ui-behaviors/parallax-scroll-effects` | layers must move at different speeds while the page scrolls. | `ui-behaviors.md` |
| `ui-behaviors/persistent-top-layer-ui` | an open dialog, popover or fullscreen element must get a new parent and stay open. | `ui-behaviors.md` |
| `ui-behaviors/physics-based-easing` | a transition must look like a spring or a bounce. | `ui-behaviors.md` |
| `ui-behaviors/platform-controls-dismiss-dialog` | a modal dialog must close with Escape, the mobile back control or an assistive gesture. | `ui-behaviors.md` |
| `ui-behaviors/prevent-page-scroll-under-modal-dialog` | the page must not scroll below an open modal dialog. | `ui-behaviors.md` |
| `ui-behaviors/same-document-transitions` | 2 views of a single-page app share an element (list thumbnail and detail image), and it must morph from one to the other. | `ui-behaviors.md` |
| `ui-behaviors/scoped-component-transitions` | 1 component must run a view transition while the rest of the page stays usable, or several components must run at the same time. | `ui-behaviors.md` |
| `ui-behaviors/scroll-completion-effects` | a highlight, focus move or animation must wait until a script scroll ends. | `ui-behaviors.md` |
| `ui-behaviors/scroll-entry-exit-effects` | an element must animate when it comes into and goes out of the scroll area. | `ui-behaviors.md` |
| `ui-behaviors/scroll-snap-realtime-feedback` | thumbnails or dots must show the next snap item during a scroll gesture. | `ui-behaviors.md` |
| `ui-behaviors/scroll-snap-state-sync` | a table of contents or side list must mark the section where the scroll stopped. | `ui-behaviors.md` |
| `ui-behaviors/scroll-target-on-load` | a scroll area must start at an item in the middle (today in a calendar, a featured picture). | `ui-behaviors.md` |
| `ui-behaviors/scrollytelling` | scroll through text sections must drive the animation of other elements. | `ui-behaviors.md` |
| `ui-behaviors/search-hidden-content` | content is collapsed, but find-in-page and links to text must still reach it. | `ui-behaviors.md` |
| `ui-behaviors/sortable-table` | the user must sort a data table by its column headers. | `ui-behaviors.md` |
| `ui-behaviors/spatial-navigation` | Arrow keys or a directional pad must move focus by visual position in a composite widget (media rows, panel grid). | `ui-behaviors.md` |
| `ui-behaviors/swipe-to-remove` | a horizontal swipe on a list row must do 1 action at once (remove, archive, mark as read, snooze). | `ui-behaviors.md` |
| `ui-behaviors/swipe-to-reveal` | a swipe must open a panel of buttons or a side menu and start no action by itself. | `ui-behaviors.md` |

## ui-components

| id | Use when | File |
| --- | --- | --- |
| `ui-components/accordion` | you build a set of sections that open and close. | `ui-components.md` |
| `ui-components/app-menu-bar` | an app needs a File, Edit, View command bar. | `ui-components.md` |
| `ui-components/breadcrumbs` | you show the path to the current page. | `ui-components.md` |
| `ui-components/card` | you build a card for content, a link or a choice. | `ui-components.md` |
| `ui-components/carousel` | you build a finite row of slides with previous, next and marker controls. | `ui-components.md` |
| `ui-components/checkbox` | you style a checkbox. | `ui-components.md` |
| `ui-components/context-menu` | an item has secondary actions on right-click or a menu button. | `ui-components.md` |
| `ui-components/copy-button` | a user copies text from a code block or field. | `ui-components.md` |
| `ui-components/dark-mode-toggle` | users can override the system color scheme. | `ui-components.md` |
| `ui-components/dialog` | you add a modal or non-modal dialog. | `ui-components.md` |
| `ui-components/spinner` | you show work of unknown length. | `ui-components.md` |
| `ui-components/hovercard` | a link shows a rich preview on hover or focus. | `ui-components.md` |
| `ui-components/menu` | a button, item or pointer opens a list of commands that users move through with arrow keys. | `ui-components.md` |
| `ui-components/navbar` | you build site navigation that collapses when links do not fit. | `ui-components.md` |
| `ui-components/navigation-drawer` | a panel slides from the edge and the user can swipe it closed. | `ui-components.md` |
| `ui-components/app-tour` | you introduce a new feature with a step next to it that stays open. | `ui-components.md` |
| `ui-components/toast` | you show a short, non-critical message about a result or event. | `ui-components.md` |
| `ui-components/progress-ring` | you show known progress in a small square space. | `ui-components.md` |
| `ui-components/progress` | you show progress of a task in a bar. | `ui-components.md` |
| `ui-components/scrollspy` | a table of contents must mark the section in view. | `ui-components.md` |
| `ui-components/stack-drill-down` | links push full views on top of each other with a swipe-back gesture. | `ui-components.md` |
| `ui-components/tabs` | a page shows 1 of several panels for the same view. | `ui-components.md` |
| `ui-components/toolbar` | a set of controls acts on an editor, canvas or preview. | `ui-components.md` |

## user-experience

| id | Use when | File |
| --- | --- | --- |
| `user-experience/content-first-noise-reduction` | a page must give most of its space and attention to content. | `user-experience.md` |
| `user-experience/form-factor-adaptation` | 1 interface must work on phone, tablet, foldable and desktop, with touch, mouse and keyboard. | `user-experience.md` |
| `user-experience/natural-interactions` | controls, overlays and scrollers need direct feedback and full non-mouse operation. | `user-experience.md` |

## visual-design

| id | Use when | File |
| --- | --- | --- |
| `visual-design/adapt-scrollbar-to-contrast-preferences` | a themed scrollbar must become clearer for users who ask for more contrast. | `visual-design.md` |
| `visual-design/apply-webgl-shaders` | a GPU shader effect must apply to live, interactive HTML. | `visual-design.md` |
| `visual-design/browser-ui-theming` | native controls, selection or scrollbars must match the design. | `visual-design.md` |
| `visual-design/color` | you select colours, check contrast or make tints. | `visual-design.md` |
| `visual-design/complex-shapes` | an element must have a free-form or soft-edged outline. | `visual-design.md` |
| `visual-design/contrast-color` | text must stay readable on a background that is not known in advance. | `visual-design.md` |
| `visual-design/custom-text-decorations` | underlines or outlines around text need a custom look or motion. | `visual-design.md` |
| `visual-design/customize-scrollbar-color-and-thickness` | a scroll container needs a custom scrollbar. | `visual-design.md` |
| `visual-design/dark-mode` | a site must support light and dark colours. | `visual-design.md` |
| `visual-design/equal-width-text-lines` | each line of a heading must fill the container width. | `visual-design.md` |
| `visual-design/export-html-media-from-canvas` | rendered HTML must be saved as an image or recorded as video. | `visual-design.md` |
| `visual-design/expose-canvas-content-to-browser-features` | canvas content must work with screen readers, find, translation, indexing and print. This guide holds the common rules for HTML in canvas. | `visual-design.md` |
| `visual-design/improve-text-layout-and-legibility` | headings or paragraphs break into ugly lines. | `visual-design.md` |
| `visual-design/interactive-content-in-3d-scenes` | a 3D scene must hold HTML that users can click, select and type in. | `visual-design.md` |
| `visual-design/precise-text-alignment` | text must align exactly with icons, padding or top edges. | `visual-design.md` |
| `visual-design/shaped-cutouts` | a card or image needs a notch or a curved cutout. | `visual-design.md` |
| `visual-design/teaser` | the end of an excerpt must fade, or fade and blur, before a paywall or link. | `visual-design.md` |
| `visual-design/typography` | you set text styles for reading. | `visual-design.md` |
| `visual-design/visual-effects` | a surface needs depth, gradients or patterns. | `visual-design.md` |
| `visual-design/visually-stable-font-fallbacks` | text must not shift or change legibility when a web font replaces a fallback font. | `visual-design.md` |
| `visual-design/visually-stable-mixed-fonts` | 2 font families in the same text or theme look different in size. | `visual-design.md` |
| `visual-design/visually-texture-content` | content itself must look worn, grainy or patterned. | `visual-design.md` |

## wasm

| id | Use when | File |
| --- | --- | --- |
| `wasm/cpp-on-the-web` | C or C++ code must run in the browser through Emscripten. | `wasm.md` |

## webmcp

| id | Use when | File |
| --- | --- | --- |
| `webmcp/overview` | a web page offers its own client-side functions as named tools to a browser assistant, and you design those tools. | `webmcp.md` |
| `webmcp/agentic-forms` | a self-contained standard form is to be a tool with markup only. | `webmcp.md` |
| `webmcp/agentic-javascript-tools` | tools depend on route or user state, or need code. | `webmcp.md` |
