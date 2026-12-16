# Combining typefaces

## Rules

- **2 faces at most.** When unsure, stay in 1 family and get contrast from
  its weights, sizes, colors, capitals and italics. That is the safer default.
- **Contrast must be obvious**, and it should run along one main axis:
  - structure: a serif with a sans
  - weight: a heavy face with a light one
  - width: a condensed face with a normal one
  - period: faces from different historical styles
  - mood: a formal face with a relaxed one
- **Lowest risk**: 2 faces drawn by the same type designer, or a superfamily that was
  drawn as a set (serif, sans and sometimes mono that share proportions).
- **Order**: pick the body face first. It carries most of the page. Pick
  the heading face second, to contrast with it.
- A request for 3 or more faces: explain that extra faces add bytes, weaken
  the hierarchy and make the page look unplanned. Offer 1 or 2 faces. Go
  further only for a concrete reason from the user, such as a fixed brand
  face plus a code face.

## Combinations to reject

- 2 faces that look nearly the same. Readers see a mistake, not a choice.
- 2 faces that both shout for attention.
- Unbalanced weight, where the heavier face overpowers its partner.
- A script face for anything beyond a small accent.
- Faces from very distant eras: flag as risky unless the clash is on
  purpose.

## How to test a combination

1. Blur your eyes or the screenshot. The heading and body levels should
   still separate.
2. View at 50% and at 200% zoom.
3. Read a full section, not just a heading.
4. Swap the roles: put the heading face on body and the body face on
   headings. If the swap looks just as good, the roles are not clear.
5. Put the pair into the real layout with real content.

## Worked case: recipe site

A family recipe site asks for a cozy look, and its ingredient lists are
long and full of amounts.

1. Body first: a warm, readable text serif such as Literata or Source Serif.
   It has the italics and bold that recipe notes need. Confirm both exist
   in the chosen family before you commit.
2. Heading second: a humanist sans such as Source Sans, for structural
   contrast and a friendly tone. Role: recipe titles, step numbers,
   navigation.
3. Quantities: set lists with tabular lining figures so numbers line up.

```css
body {
  font-family: "Literata", Georgia, serif;
}

h1, h2, h3, nav {
  font-family: "Source Sans 3", system-ui, sans-serif;
}

.ingredients {
  font-variant-numeric: lining-nums tabular-nums;
}
```

## Worked case: 2 near-identical grotesques

The user suggests 2 plain grotesques: face A on headings, face B on body
text. Side by side they are hard to tell apart.

Answer: the 2 faces are too close. Readers cannot tell that the difference
is deliberate, and the page pays for 2 downloads. Offer one of:

- 1 family only, with headings in a heavier weight and a larger size.
- A structural contrast: keep the sans for body and put a serif on
  headings.
