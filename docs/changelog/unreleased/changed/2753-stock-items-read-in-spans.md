- `masters` reads a book with more than 489 stock items instead of refusing it: the items are counted
  first, then read in AlterID spans of at most 489 items each, up to 100 spans, and returned as one
  list only when Tally's own number of items is the number counted and the items read are exactly
  those counted. A count that is not Tally's, and items that need more spans, are refused as
  `masters_census_refused` before any item is read; spans that do not return the items counted refuse
  the whole read as `masters_bound_premise_violated`. PARTIAL: tested on
  repeated captured rows; a lab script sent the span request to one synthetic book of 653 items,
  and Bridge has not run it against a live book (part of #2753).
