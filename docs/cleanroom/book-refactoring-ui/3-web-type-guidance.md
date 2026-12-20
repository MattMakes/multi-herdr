# Guidance for choosing, combining and setting type on web pages

Spec `spec-web-type-guidance` for the skill `web-typography`.

An advisory skill for an agent. It helps a user pick typefaces for a site, combine at most two of them, set size, measure and leading for comfortable reading, build a heading hierarchy, make text scale across screen widths, and load web fonts fast. It scores a page against a ten-item readability checklist and reports which items fail. It carries no executable code and needs no access beyond the files the user shows it.

## Purpose

Give practical, reasoned advice on web type: how to judge a typeface, which faces to combine, which numeric values to use for body copy and headings, how to make sizes fluid between small and large viewports, and how to deliver font files without blank or jumping text.

## Triggers

- The user asks which typeface or font combination to use for a site or app.
- The user asks about leading, line length, a heading scale or a size hierarchy.
- The user asks how to make text sizes adapt to phone, tablet and desktop widths.
- The user asks how to load web fonts quickly, or reports invisible or flashing text while fonts load.
- The user asks about variable fonts, OpenType features or font subsetting.
- The user says that the text on a page is hard to read and wants a review.
- The user must decide between fonts installed on the device and downloaded web fonts.
- The user designs long articles or documentation and wants them to be comfortable to read.

## Outputs

- A readability score from 0 to 10, with each failing checklist item named and a fix for each.
- A recommendation of 1 or 2 typefaces, with the role of each face and the reason for the choice.
- Concrete values for body size, line length, line spacing and heading sizes, given in CSS units.
- Short CSS examples, written fresh for the user's case, that apply the recommended values.
- A font delivery plan: file format, which files to preload, which display behavior to use, subsetting and a size budget.

## Public contract

- config-key `font-display`: CSS descriptor in a font face rule that controls what the browser shows while a web font downloads. The values in scope are swap, block, fallback, optional and auto.
- function `clamp`: CSS function that keeps a value between a lower and an upper bound. The skill uses it for fluid text sizes and fluid padding.
- file-format `WOFF2`: The compressed web font format that the skill recommends first.
- file-format `OpenType`: The public font format standard. The skill names it for its optional layout features (ligatures, figure styles, small caps, fractions) and advises against raw files of this format as web downloads.
- file-format `WOFF`: The older web font format that the skill allows as a second source for old browsers.
- constant `ch`: CSS length unit equal to the advance width of the zero glyph. The skill uses it to cap line length.
- config-key `font-variation-settings`: Low-level CSS property for variable font axes. The skill prefers standard properties when they exist.
- config-key `font-feature-settings`: Low-level CSS property that switches OpenType features on or off.
- config-key `font-variant-numeric`: High-level CSS property for figure styles such as tabular or old-style digits.
- config-key `size-adjust`: Font face descriptor that scales a fallback font. It works with the ascent-override, descent-override and line-gap-override descriptors to match a custom font's metrics.
- config-key `unicode-range`: Font face descriptor that limits a font file to a set of code points, for per-language subsets.
- config-key `text-wrap`: CSS property whose balance value spreads heading words evenly across lines, to avoid an orphan word.
- config-key `rel=preload`: HTML link relation that fetches a critical font file early. It needs the font destination, the font MIME type and the crossorigin attribute.
- constant `system-ui`: CSS generic family keyword for the operating system's interface font, a zero-download option.

## Behaviors

- b1. Given A page, a stylesheet or a description of a design that the user wants assessed., when The skill reviews it., then It checks 10 items (listed in the invariants), counts how many pass, states that count as a score out of 10, and names every failing item with a concrete fix. A score of 9 or 10 means the page is in good shape. A score near 5 means readable text that lacks line-length limits, fallbacks or zoom tolerance. A score of 3 or less means serious problems such as tiny body copy, unlimited line length, text hidden while fonts load, or a flat hierarchy.
- b2. Given A design task in which text plays a role., when The skill classifies the text., then It separates short, attention-seeking text (headlines, buttons, navigation, logos) from text that people read at length (body copy, articles, docs). For short text it weighs personality and distinctiveness. For long text it weighs comfort and readability over long sessions, and it favors plain, versatile workhorse faces.
- b3. Given The user asks why a layout feels tiring or slow to read., when The skill explains the cause., then It explains that eyes move in short jumps of roughly 7 to 9 characters and pause to take in words, and that skilled readers recognize word outlines. It distinguishes legibility (can letters be told apart, a property of the face) from readability (can text be read for a long time, a property of size, spacing and measure), and it notes that a legible face can still be set badly.
- b4. Given A candidate typeface for a project., when The skill evaluates it., then It checks visual evenness (consistent stroke weight, even gray when a paragraph is viewed with squinted eyes), kerning on hard pairs, hinting and crisp rendering at 14 to 16 pixels, a complete character set for the target languages (accents, real quotes, dashes, currency signs), at least regular, bold and italic styles, a generous x-height, open counters and apertures, and clearly distinct confusable glyphs such as capital I, small l and the digit one. It requires a test at the real sizes, on the real devices and browsers, with real content instead of placeholder text.
- b5. Given A candidate typeface with strong thick-and-thin stroke contrast., when The skill decides where it may be used on screen., then It limits the face to large display sizes, because the thin strokes fade at small sizes.
- b6. Given Two or more finalist typefaces., when The skill compares them., then It tells the user to set the same paragraph in each, view it at half, normal and one-and-a-half zoom, check it on phone and desktop, actually read it, look away and back, compare file sizes and confirm that every needed glyph exists. It advises trust in the reading experience.
- b7. Given The user needs a typeface choice., when The skill picks one., then It starts from the job of the text and the tone of the content, not from taste or trend. It may give different faces to body, headings and interface text. It confirms that the family has the weights and italics needed before it commits. It may name well-known free or system faces as starting points, chosen fresh for the user's context.
- b8. Given The user wants to combine typefaces., when The skill recommends a combination., then It allows at most 2 faces and says that 1 family with weight, size, case, color and style variation is the safer default when in doubt. It requires obvious contrast between the 2 faces, along one axis: structure (serif with sans), weight, width, historical period or mood. It suggests that faces from one designer, or a superfamily planned as a set, combine with the least risk. It picks the body face first and the heading face second.
- b9. Given A proposed combination of typefaces., when The skill tests it., then It rejects near-identical faces, two faces that both demand attention, unbalanced weights where one face crushes the other, and script faces used for anything except a small accent. It flags faces from distant eras as risky unless chosen on purpose. It checks hierarchy with blurred vision, at 50 and 200 percent zoom, by a real read, by swapping the heading and body roles, and inside the real layout.
- b10. Given Body copy on a page., when The skill sets its measurements., then It sets body size to no less than 16 pixels and prefers about 18 pixels for reading-heavy pages and phones. It limits line length to between 45 and 75 characters, with about 65 as the target, by a maximum width in character units. It sets line spacing between 1.4 and 1.8 for body copy, more for longer lines, about 1.3 to 1.4 for interface text and about 1.1 to 1.25 for headings.
- b11. Given A page with several levels of headings., when The skill builds the hierarchy., then It uses a fixed ratio between 1.2 and 1.5 from one heading level to the next. Between neighbor levels it varies size, weight or color, at most 2 of the 3. It keeps more space above a heading than below it, so the heading attaches to its own text. It does not skip heading levels. It checks the result with squinted eyes.
- b12. Given A layout that must work from narrow phones to wide desktops., when The skill makes the type responsive., then It bounds each fluid size between a minimum and a maximum, with a viewport-based middle term, so text never grows or shrinks without limit. It explains how to derive the middle term from a chosen small size at a small viewport and a chosen large size at a large viewport. It allows breakpoints that raise body size and line spacing on wider screens, prefers a mobile-first order, and suggests container-based rules when a component must adapt to its own width. It warns that a bare viewport unit with no bounds is unsafe.
- b13. Given A phone layout., when The skill picks the body size., then It does not shrink body copy for phones, because people often hold phones farther away than designers expect. It keeps body copy at 17 to 18 pixels on phones and makes the heading scale tighter there.
- b14. Given A site that downloads custom fonts., when The skill plans font delivery., then It recommends WOFF2 first with an optional WOFF fallback, and it advises against raw TrueType or OpenType files, EOT and SVG fonts on the web. It keeps total font weight under about 200 kilobytes, with under 100 as fast. It loads only the weights in use, considers one variable font in place of several static files, subsets to the needed character ranges, and preloads no more than 2 or 3 files that are visible on first paint.
- b15. Given A custom font face declaration., when The skill chooses its display behavior., then For body copy it picks the swap behavior so fallback text shows at once. For display text where a flash is jarring it allows a short block. It describes the fallback and optional values as compromises for speed. It advises against leaving the choice to the browser.
- b16. Given A font stack in a stylesheet., when The skill reviews fallbacks., then It requires installed fonts and a generic family at the end of every stack. It prefers fallbacks with metrics close to the custom face, and it can tune a local fallback with size and ascent, descent and line-gap overrides so the page does not shift when the custom font arrives. It offers the system interface keyword as a zero-download option.
- b17. Given A font with OpenType features., when The skill applies them., then It turns on standard ligatures for prose and turns them off for code. It uses old-style figures in running text and tabular lining figures in tables. It uses real small caps for acronyms and fraction glyphs where useful. It prefers the high-level font-variant properties over the low-level feature property when both exist, and guards them with a feature query.
- b18. Given A variable font., when The skill configures it., then It declares the weight range and width range the file supports, and it prefers the standard weight, stretch and style properties over raw axis settings. It points out the benefits: one smaller download, intermediate weights, and smooth changes of weight or width.
- b19. Given A team that needs to talk about type precisely., when The skill explains letter structure or classification., then It defines the vertical metrics (baseline, x-height, cap height, ascenders, descenders), the inner shapes (counter, aperture, bowl), stroke parts, terminals and serifs, and stroke contrast levels. It classifies serif faces (old style, transitional, didone, slab), sans faces (grotesque, neo-grotesque, humanist, geometric), and script, display and monospace faces, each with typical uses. It replaces vague feedback with precise statements, for example a remark about too-small x-height instead of a remark that text looks odd.
- b20. Given A recommendation that touches licenses, hierarchy or subsetting., when The skill gives it., then It reminds the user to confirm that the font license covers web embedding. It refuses to use small or faint type to hide fees, disclaimers or opt-outs. It warns against subsets or removed styles that drop glyphs or emphasis that some readers need.
- b21. Given A common problem that the user reports., when The skill diagnoses it., then It maps the symptom to a fix: cramped text gets more leading and paragraph space; lines that are too long get a character-based maximum width; headings that float away get less space above; blurry text gets a smoothing, weight or size change; slow fonts get subsetting, swap and preload; small body copy gets 18 pixels; a weak hierarchy gets bigger size or weight steps; clashing faces get one family or stronger structural contrast; placeholder text gets replaced with real content.

## Errors

- When the user gives no page, stylesheet or design description, the skill asks for one before it scores anything, and it gives general guidance only if the user wants it.
- When a needed fact cannot be seen (font file size, license terms, behavior at 200 percent zoom), the skill marks that checklist item as unverified instead of passing it.
- When the user asks for a pairing of 3 or more faces, the skill explains the risk and proposes 1 or 2 faces, unless the user gives a specific reason.

## Invariants

- The 10 checklist items for the score are: body copy at 16 pixels or more; line length below 75 characters; body line spacing at 1.4 or more; clear contrast between type levels; a test at real sizes on real screens; total font weight below 200 kilobytes; a fallback font in each stack; a page that still works at 200 percent zoom; headings without a single orphan word on the last line; links that look different from plain text.
- Every review states the current score and names each failing checklist item.
- The skill never recommends more than 2 typefaces without an explicit reason from the user.
- Every CSS example is written fresh for the user's case and uses only standard CSS.
- The skill text contains no shopping links with referral or affiliate tags. A book recommendation names the title, author and publisher only, or links to a neutral page without a tracking tag.
- The skill text does not point to companion skills that are not installed. It may say that general interface-design advice is a separate topic, without naming a skill.
- Every link label in the skill names the site that the link actually opens.

## Test scenarios

- t1. Score a weak blog stylesheet. Expected: A low score (3 or less) that names at least these failures: body size, line length, line spacing, missing fallback, font weight over budget. Each failure has a fix, for example 18px body, a 65 character maximum width, 1.6 leading, a generic fallback and one variable WOFF2 file.
- t2. Recommend a combination for a recipe site. Expected: 1 or 2 faces with clear contrast, the body face chosen first, a stated role for each face, a check that italics and bold exist, and tabular or lining figures for quantities.
- t3. Reject a weak combination. Expected: The skill says the faces are too similar and proposes either 1 family with weight and size contrast or a structural contrast such as a serif heading face.
- t4. Build a fluid body size. Expected: A bounded fluid value with a 1rem minimum, a 1.25rem maximum and a middle term that combines a rem part and a viewport-width part, plus a short note that explains how the middle term comes from the two chosen points.
- t5. Fix invisible text while fonts load. Expected: The swap display behavior for body fonts, a preload for at most 2 or 3 visible font files, WOFF2 files, subsetting, and a metric-matched local fallback to limit layout shift.
- t6. Assess a high-contrast display face for body copy. Expected: The skill limits the face to large headings and proposes a lower-contrast body face, because the hairlines disappear at small sizes.
- t7. Refuse a manipulative hierarchy. Expected: The skill declines to hide the fee and recommends a size and contrast that make it readable.
- t8. Further reading contains no tracking. Expected: The answer names a book by title and author, and it contains no link with an affiliate or referral tag.

## Open questions

- The source mentions a desktop font subsetting tool from a public Python font library. It is unclear if the rewritten skill should name such a tool or describe subsetting only in general terms.
- The source lists many named typefaces and online calculators as examples. It is unclear which public resources the rewritten skill should cite, if any. Each cited link must have a label that matches its destination.
