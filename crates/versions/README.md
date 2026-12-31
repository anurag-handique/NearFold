# Likely versions of one document (DUP-04)

`group` takes the files, the pairs of documents with much wording in common (DUP-03) and what the person
decided, and returns groups of likely versions. It uses fixed rules. There is no AI model, no dependency, no
file access and no network code.

It never says which version is the right one. Each file comes with the strongest reason why it is in the group,
and a group has notes where names and dates disagree, such as a "v3" that was changed before the "v1".

## What is grouped

| Names | Wording in common |
|---|---|
| Differ only in marks: v2, version 2.1, rev 3, (1), Copy of, draft, final, signed, old, new, and some Hindi words | 60 of 100 or more |
| One has more words: "proposal" and "project proposal" | 90 of 100 or more |
| Anything | The same text |

The person's decision wins: `Together` joins two files, and `Apart` keeps them in different groups, also when a
third file would have joined them. The two limits are starting points, not measured optimums.

## What stays apart

Documents made from one form look like versions and are not. So these are never grouped by their wording alone:

- Names with different numbers or dates: "invoice-0412" and "invoice-0398", "statement 2025-10" and "statement
  2025-11". This also misses real versions that are only told apart by a date. They stay in the list of similar
  files, and the person can join them.
- Names that each have a word of their own: "contract Asha" and "contract Ravi".

A number at the end counts as a version only if the plain name exists too: "proposal" and "proposal 2".

## Known limits

- It only knows the pairs it is given. If each document is compared with the oldest one only, a late version with
  little left of the first is missed.
- An empty form and one filled copy can form a group.
- The change date is the one of the file. Copying or downloading can change it.
- "final" and "signed" are what the name says. The document is not checked for a signature.
- The Hindi words were not checked by a Hindi speaker.
- Nothing was measured on real documents.
