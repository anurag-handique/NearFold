# Dates, amounts and organisations (DOC-09)

`find` reads the text of one passage or document and returns the dates, amounts of money and organisations in
it, each with its exact place in bytes. It uses fixed rules and word lists for English and Hindi. There is no
AI model, no dependency, no file access and no network code.

Try it on a text file: `cargo run -p nearfold-fields --example fields -- notes.txt`

## What is found

| | Examples |
|---|---|
| Dates | 15/08/2026, 15-08-2026, 15.08.2026, १५/०८/२०२६, 2026-08-15, 15 August 2026, 15th day of August, 2026, 15-Aug-2026, August 15, 2026, 15 अगस्त 2026, 1 से 15 अगस्त |
| Incomplete dates | August 2026 (no day), 15 August (no year) |
| Amounts | ₹1,23,456.78, Rs. 5,000/-, INR 500, रु० 500, 500 रुपये 50 पैसे, ₹2 crore 50 lakh, 5 लाख 25 हज़ार रुपये, Rupees Five Lakh Only, साढ़े तीन लाख रुपये, and $, € and £ |
| Organisations | Names with a legal form (Pvt. Ltd., LLP, प्रा. लि.), with a word for a kind (Bank, University, Ministry, विश्वविद्यालय), after "M/s" or मेसर्स, and after a label such as "Vendor:" |

## What is unclear

An unclear value lists every meaning that the rules know. Show it as unclear and do not pick one.

| Written | Can be |
|---|---|
| 03/04/2026 | 3 April or 4 March. Other dates in the document do not settle it |
| 15/08/26, 15 Aug 26 | 2026 or 1926 |
| Aug 26 | 26 August, August 2026 or August 1926 |
| ₹500 Cr | 500 crore, or 500 of credit on a bank statement |
| ₹5 L | 5 lakh, or ₹5 before a name that starts with L |
| ₹5-10 lakh | The first amount is ₹5 lakh or ₹5 |
| €1.234, €12,50, ₹5 000 | The sign or space can stand for thousands or not |

Two-digit years are read as standing last. 26-12-31 is taken for 26 December, and not for a year first.

12/25/2026 is clear, because it only exists with the month first.

Two more warnings are part of the result:

- An amount without a currency is only given for lakh and crore. "5 lakh" can count people.
- An organisation has `sure: false` when it may be no organisation or its name may start or end elsewhere. Only
  names with a legal form can be sure. Hindi names are almost always unsure, because Hindi has no capital letters.

## What is not found

- Dates: relative ones ("tomorrow"), 08/2026, dates in words, other calendars (Saka, Vikram, Hijri), years before
  1500 or after 2199. A date that does not exist, such as 31/02/2026, is left out.
- "15 March to 20 April 2026" gives the first date without a year.
- Amounts: other currencies, "pounds" in words, a plain number in a table column such as "2,500.00", amounts with
  wrongly placed commas such as ₹12,3456, and "about", "over" or brackets that mean less than zero.
- "Rs" and "$" are used in several countries. The result says rupee or dollar, not which one.
- Organisations: a plain name such as "Harbour Print", or initials such as "SBI", without a label or one of the
  words above. Names in other languages.
- Anything cut in two by the end of the given text or by an empty line.
