# Study notes

`notes_sets` defines the ordered section headings. A set has two to six
sections. The first and last share their open/closed state with the first
and last sections of the other sets. `strip_suffix` is optional.

Each `notes_parts` item links a `set` to one atlas `layer` and supplies one
`notes` text reference per heading. The first matching item wins: put a
specific exception before a broader rule (for example, first rib before ribs).

Use lowercase mesh names. The matcher removes one leading `left ` or `right `
unless `sided` is true, then strips the first matching suffix from the set.
An exact `is` name or any one of the `rules` can match. Within one rule all
specified fields must match. `is`, `has`, `starts` and `ends` each accept any
of their strings. `not_has` and `not_starts` exclude every listed string.
Spaces inside patterns matter.

Reuse `@notes.…` keys for shared text. Put the English wording in `text/en.json`.
