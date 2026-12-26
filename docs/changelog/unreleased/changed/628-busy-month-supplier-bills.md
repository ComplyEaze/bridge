- A GST Purchase on a busy book is no longer always refused when a month of its supplier bill's
  financial year is predicted, from its number read, to hold too many vouchers to read whole, as
  it was in 0.9.0. Such a month is now read for the vouchers touching the supplier's ledger
  alone, with the request the `outstandings` party detail already sends. A month predicted within
  the budget whose whole read still proves too large or too slow is refused as before. The build,
  the post and the approval window say when this happened: the result lists each such month in
  `supplier_bill_ledger_only_months` with a warning, and the window's checked line opens with how
  many months were read by the supplier's ledger only and that a copy there may be missed. In
  those months a copy of the bill is not found when it is under another ledger tied to the
  supplier only by its GSTIN, under another ledger of the same supplier with no GSTIN (a second
  ledger, or an earlier one since renamed), or written with its bill number another way that
  only the bill date would show. A copy that is found is refused as possibly booked, since that
  read carries no bill date. A well-formed answer with no voucher is taken as a month with no
  copy: whether the read returned every voucher of the ledger is not checked. A busy month is
  still refused as `purchase_supplier_bills_not_checked`, the detail naming the code, when that
  narrower read is too large or too slow as well, is a failure or fails Bridge's checks, or when
  the supplier's ledger name cannot be sent in it. A name can be sent only if it is 1 to 1,024
  characters of ASCII letters, digits and single spaces (no space at either end) and holds none of
  the words and, or, not, is, in, contains, like, between, starting, ending, with, equal, greater,
  less or than, in any case: so "Mehta and Sons", "M/s Mehta & Co." and "Mehta-Sons" are refused,
  and "Mehta Sons" is read. The narrower check was run on one synthetic lab book, for one
  supplier: it found the one copy of each of two bills under that supplier's own ledger, and a
  bill with no copy was posted and verified.
  **Downgrade:** once a Purchase with such a
  month is saved, do not install 0.9.0 or an older release on this computer: it can refuse this
  computer's import journal, and then every import and verification stops there. To recover,
  install this release or a later one again. Do not edit the journal by hand (#628).
