# Fixture provenance: POP-3 and opening stock (#1486)

Every book here is invented, with round figures and plain names: no fixture is a Tally read of any real assessee.

## What these fixtures establish, and what they do not

A ledger-wise trial balance of a book with integrated inventory leaves out the opening stock, which Tally holds on the stock items. POP-3 now adds the book's `opening_stock` term before it tests the opening and closing sums (#1486). Each book sets that term through the edge-book key `opening_stock` and runs `trial_balance`, whose dump carries the book invariants.

- `edge-books/pop3_stock_balanced.json`: the ledger openings sum to minus the opening stock. With the stock added the trial balance ties, and POP-3 reports nothing.
- `edge-books/pop3_stock_difference.json`: a difference in opening balances remains after the stock. POP-3 names the ledger sum, the stock and that difference on both sums.
- `edge-books/pop3_stock_unknown.json`: the trial balance does not start on the books' first day, so the stock is not taken. POP-3 reports the ledger sum and says why.
- Not reached: how `load_book` decides the term from a read. The crate's unit tests and `tests/read_store.rs` cover that, on the synthetic read.
- Regression fixtures only: they prove the port and the reference agree on the same book, and nothing about reading Tally. The evidence for real books is local parity on real reads, never committed.

## How they were produced

At the reference engine (a private repository), commit `45f28ef9` (its change for #1486: `6368867a`, then the reason text in `45f28ef9`), under Python 3.13:

    uv run -q --python 3.13 --with openpyxl --with xlrd --with python-docx --with jsonschema \
        --with striprtf --with pdfplumber python parity/edge_golden.py ENGINE \
        tests/fixtures/edge-books/NAME.json tests/fixtures/golden

The books are hand-written scenarios, not generated from any data. All 268 edge goldens already pinned regenerate byte-identical at that commit.

#1497 widened the reason text `pop3_stock_unknown.json` names, so that book's bytes changed. Its golden was regenerated at reference commit `1631fe9a` (the change for #1497), with the same command. Only its two POP-3 details changed, and its `.order.json` did not.

## Declared behaviour difference (#1602)

The reference reads a book's opening stock as a known zero in two cases, and this crate no longer does (parity-spec §12, ruling of 26 October 2026):

- a stock-items part that parses but lists no stock item: the opening stock is unknown, with the reason "not taken: the read's stock items part lists no stock item; if the company keeps no stock, this is nil";
- a part whose items carry no opening value at all: unknown, with the reason "not taken: no stock item carries an opening value". One item without a value beside valued ones still counts as nothing, and an opening value of 0.00 is a value.

The crate also refuses a total of opening values that does not fit in its paise total ("not taken: the stock items' opening values add up to more than can be held") instead of wrapping it; the reference sums without a bound, so no real book differs there.

No committed golden or edge book reaches either case (edge books set the opening stock directly, and the one committed read has `ISINTEGRATED` set to `No`), so no golden moves and the divergence registry holds no record. The test book is the unit test `book::tests::opening_stock_is_taken_only_for_a_trial_balance_from_the_books_first_day`, on stock-items parts written in the test; it pins the change until a Chartered Accountant's hand-worked answer for such a book is recorded. Not measured: whether Tally omits an opening value of zero, which would make a book with no opening stock read as "no stock item carries an opening value".

## Declared behaviour difference (#1605)

The reference treats a company part with no `ISINTEGRATED` flag, or an empty one, as a company that does not keep inventory integrated with its accounts. This crate no longer does (parity-spec §12, ruling of 26 October 2026): whether or not the read carries stock parts, the opening and closing stock are unknown, each with the reason "not taken: the company's ISINTEGRATED flag was not read". A flag of `Yes` or `No` is read as before.

For POP-3 the reference, reading such a company as not integrated, has no opening stock term, so it would give its plain detail on such a book, "TB {key} sums to {sum} paise". That follows from the reference's code and was not re-measured on a book: the measurement recorded on #1605 on 13 October 2026 covered the stock terms and the `financial_statements` stock basis. This crate names the unknown opening stock, as it does for its other reasons: "TB {key} sums to {sum} paise; opening stock not taken: the company's ISINTEGRATED flag was not read".

No committed golden or edge book reaches this case (the one committed read has `ISINTEGRATED` set to `No`; edge books set the stock terms directly, and the `stock_quiet` edge book's unknown flag feeds only the `stock` test's own input), so no golden moves and the divergence registry holds no record. The test books are the unit tests `book::tests::opening_stock_is_taken_only_for_a_trial_balance_from_the_books_first_day` and `invariants::tests::pop3_without_a_stock_term_reads_as_before_and_names_an_unknown_one`, on typed inputs, and `tests/read_store.rs::a_read_whose_integration_flag_was_not_read_takes_no_stock_term`, which removes the flag from the committed synthetic read, and then empties it. Not measured: how often Tally omits the flag, and whether it ever does so for an integrated company.

## Bytes

| File | Bytes | SHA-256 | Path |
| --- | ---: | --- | --- |
| `pop3_stock_balanced.json` | 799 | `9e00078f36fabeb5ab08922cc2ee10ece9d88f9bd8ee40979ab8a7087059f9aa` | `edge-books/pop3_stock_balanced.json` |
| `pop3_stock_difference.json` | 802 | `215d842eeb736d605b7b80ff97db4bb69877c1c0c8722f81995660c1e9bd28aa` | `edge-books/pop3_stock_difference.json` |
| `pop3_stock_unknown.json` | 907 | `8b8d9192b053d435760bcc31eadc80aeb8188f4723156e1465cd773f9473eca0` | `edge-books/pop3_stock_unknown.json` |
| `edge.pop3_stock_balanced.trial_balance.json` | 5,957 | `112678a801a38c5a1f18b0f39f30b0796376014d2923f94a5ad3b035a62ef36b` | `golden/edge.pop3_stock_balanced.trial_balance.json` |
| `edge.pop3_stock_balanced.trial_balance.order.json` | 75 | `e7b6c8fc2c54ccd1de1d7cfdd43ae2a73c16ad0d0ae4ba0aa0b91b082165d2c1` | `golden/edge.pop3_stock_balanced.trial_balance.order.json` |
| `edge.pop3_stock_difference.trial_balance.json` | 6,399 | `8764115ea04aedb8d961195d73a4c1cce88bb7388e79acff6acc9218cef49c23` | `golden/edge.pop3_stock_difference.trial_balance.json` |
| `edge.pop3_stock_difference.trial_balance.order.json` | 75 | `e7b6c8fc2c54ccd1de1d7cfdd43ae2a73c16ad0d0ae4ba0aa0b91b082165d2c1` | `golden/edge.pop3_stock_difference.trial_balance.order.json` |
| `edge.pop3_stock_unknown.trial_balance.json` | 6,425 | `de00f1e4c1b7f93a32bd448723dca610580a9e5b088d296e4b5bc44ba1738ba7` | `golden/edge.pop3_stock_unknown.trial_balance.json` |
| `edge.pop3_stock_unknown.trial_balance.order.json` | 75 | `e7b6c8fc2c54ccd1de1d7cfdd43ae2a73c16ad0d0ae4ba0aa0b91b082165d2c1` | `golden/edge.pop3_stock_unknown.trial_balance.order.json` |
