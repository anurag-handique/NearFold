# Tables: not tested yet

Features: DOC-08.

- [ ] The tables of a real Word, Excel and CSV file are shown correctly. 
- [ ] A table saved as CSV opens correctly in Excel, with Hindi and other special letters.
- [ ] The tables of real PDFs, such as a bank statement, a price list and an invoice, have the right cells.
- [ ] A table without lines between its columns has the note to compare it with the PDF, on the screen and in the CSV file.
- [ ] A scanned PDF says that tables on pictures are not found.
- [ ] A PDF of several hundred pages: it takes at most two minutes and Nearfold can be used meanwhile.

Known: in Hindi tables made with some fonts, a word can get a space too many.

How to try: pick a Word, Excel, CSV or PDF file, choose **Show tables**, then **Export CSV**.

## What happened

1 January 2027, Ubuntu 24.04 in the cloud and the installed app on GitHub's Windows machine, with made-up files. Made-
up Word, Excel, CSV and PDF files showed the right cells, and the CSV kept its Hindi. No real document was used and
nothing was opened in Excel, so nothing is ticked.
