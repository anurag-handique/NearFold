# File rules (ORG-06, checks for ADV-04)

A rule says: when a file is new (or changes) in a folder, and all conditions hold, then suggest a move, suggest a
new name, or tell the person. This crate only answers with suggestions. It opens, moves and renames nothing, runs
nothing, and has no action for deleting, opening or running a file. The app uses it through
`crates/core/src/file_rules.rs`.

- **Off until activated.** A new or changed rule is off. `RuleSet::turn_on` needs a complete `Preview` of exactly
  that rule.
- **What it can look at:** folder, type, words in the name, words in the text, size.
- **Text that was not read** is counted as unknown, not as "no". Show that number in the preview.
- **Order counts.** The first rule that suggests a move or a new name for a file wins. If that rule depends on
  text that is not known, no later rule takes its place.
- **Names:** a taken name gets a number, such as `a (2).pdf`. A new name always keeps the file's type.
- **Shown, but not offered:** cloud-only files, and programs, unless the rule names their type.
- **Circles:** `RuleSet::circle` finds rules that would send a file round and round, for a warning.

## A rule written by a model

`read_model_rule` accepts one rule in a fixed form and refuses everything unknown in it. `describe` says in plain
English what the rule does, made from the rule itself. `doubts` marks what the person did not say, and requests that
no rule can carry out, such as "delete", "except" or "every Friday". It knows only English words, and no doubt is not
proof that the rule is right. It has only been tried with made-up answers, not with a real model.

## For the connection

- Give `File::happened` as `New` also for a file that was moved into the folder, but not for one that Nearfold itself
  moved, renamed or put back by undo.
- `Facts::name_taken` must look at the disk, not only at the index. Whoever carries out a suggestion must check the
  file and its new place again.
- The two folders of a move must be on the same drive. The organiser can only move inside one approved folder today.
- Store `RuleSet::save()` and tell the person when `load` says that a rule was lost.

## Not there

Rules by time, such as "large files added this week" on Fridays; "not" and "except"; rules for whole folders.
