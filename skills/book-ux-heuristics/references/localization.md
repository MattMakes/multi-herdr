# Localization checks

Use for products aimed at more than 1 language or market.

- **Right-to-left:** if Arabic, Hebrew or Persian users are expected, the layout
  mirrors correctly (navigation, icons with direction, progress).
- **Text growth:** labels and containers leave room for longer text after
  translation (a common rule of thumb is about 30%, unsourced). Nothing is
  clipped or overlaps.
- **No text in images:** words baked into images cannot be translated.
- **Symbols and colours:** none carry an unwanted meaning in a target culture
  (gestures, animals, colours of mourning or luck).
- **Names, addresses, phone numbers:** fields are flexible. Do not force first
  and last name. Allow addresses with no postal code. Accept international
  phone formats.
- **Dates:** use a date picker or a format that cannot be misread, for example
  "3 Feb 2027" instead of "03/02/2027".
- **Locale formats:** numbers, currency and dates follow the user's locale.
- **Units:** metric or imperial as the region expects.
- **Fonts and encoding:** fonts cover every needed script, and text is stored
  and sent as UTF-8.
