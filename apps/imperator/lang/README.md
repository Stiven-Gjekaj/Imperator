# Translations

`imperator.pot` has all texts of the application. A program writes this file.
Do not change it by hand.

## Add a language

1. Copy `imperator.pot` to a file with the code of the language, for example
   `de.po` or `pt_BR.po`.
2. Write the code after `Language:` and the name of the language after
   `X-Language-Name:`. Write the name in the language itself.
3. Write the correct `Plural-Forms:` for the language.
4. Write each translation after `msgstr`.
   Keep the signs `{}`, `{n}`, and the names in braces such as `{piece}`.
   A text with no translation stays in English.
5. Build the program. The settings then have a choice of the language.

The names of the openings, the opponents, and the boards have no translation.

## Change a text

Write the text in English in the code:

- In a `.slint` file, use `@tr("The text")`.
- In a `.rs` file, use `t("The text")`, or `tf("{} games", &[&number])` for a
  text with values.
- If a different function shows the text, write `mark("The text")`.

Then start these commands. The second one adds the new texts to a translation
and keeps its other texts.

    python3 scripts/texts.py
    python3 scripts/texts.py apps/imperator/lang/de.po

## Find a text that has no place in the template

This build has a language `xx` that shows each text in brackets. A text with
no brackets is not in the template.

    IMPERATOR_TEST_LANGUAGE=1 cargo run -p imperator
